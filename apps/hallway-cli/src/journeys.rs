//! Journeys: tasks a person does, as the keys they press, with a budget of actions. Measured
//! headlessly through the real keymap, so a change that makes a task take more keys shows up.
//!
//! A journey file (`journeys/*.json`):
//! `{"name", "scenario", "description", "budget", "setup": [{"command", "params"}], "keys": [...], "expect": [...]}`.
//! A key is written as a shortcut (`Ctrl+K`, `Enter`) or `text:…` for typing, which counts as
//! one action however long the text is. An expectation is `{"pointer": "/view/…"}` (JSON pointer
//! into `ui.inspect`) with one of `equals`, `contains`, `notContains` (on the JSON text of that
//! value) or `allZero` (every number under that key name is 0).

use std::path::Path;

use hallway_automation::Host;
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Serialize)]
pub(crate) struct Outcome {
    pub(crate) name: String,
    pub(crate) file: String,
    pub(crate) actions: usize,
    pub(crate) budget: usize,
    pub(crate) failure: Option<String>,
}

impl Outcome {
    pub(crate) fn passed(&self) -> bool {
        self.failure.is_none() && self.actions <= self.budget
    }
}

fn check(state: &Value, e: &Value) -> Result<(), String> {
    let pointer = e.get("pointer").and_then(Value::as_str).ok_or("an expectation needs `pointer`")?;
    let found = state.pointer(pointer).ok_or_else(|| format!("{pointer}: not on screen"))?;
    let text = found.to_string();
    if let Some(want) = e.get("equals")
        && found != want
    {
        return Err(format!("{pointer}: expected {want}, saw {found}"));
    }
    if let Some(want) = e.get("contains").and_then(Value::as_str)
        && !text.contains(want)
    {
        return Err(format!("{pointer}: expected it to contain {want:?}"));
    }
    if let Some(want) = e.get("notContains").and_then(Value::as_str)
        && text.contains(want)
    {
        return Err(format!("{pointer}: expected it not to contain {want:?}"));
    }
    if let Some(key) = e.get("allZero").and_then(Value::as_str) {
        let mut bad = 0;
        count_nonzero(found, key, &mut bad);
        if bad > 0 {
            return Err(format!("{pointer}: {bad} `{key}` values are not 0"));
        }
    }
    Ok(())
}

fn count_nonzero(v: &Value, key: &str, bad: &mut usize) {
    match v {
        Value::Object(m) => {
            for (k, val) in m {
                if k == key && val.as_u64().is_some_and(|n| n > 0) {
                    *bad += 1;
                }
                count_nonzero(val, key, bad);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| count_nonzero(x, key, bad)),
        _ => {}
    }
}

fn run_one(j: &Value) -> Result<usize, (usize, String)> {
    let scenario = j.get("scenario").and_then(Value::as_str).unwrap_or("busy-org");
    let mut host = Host::fixture(scenario).map_err(|e| (0, e))?;
    for s in j.get("setup").and_then(Value::as_array).into_iter().flatten() {
        let cmd = s.get("command").and_then(Value::as_str).unwrap_or("");
        host.execute(cmd, s.get("params").unwrap_or(&Value::Null)).map_err(|e| (0, format!("setup {cmd}: {e}")))?;
    }
    let mut actions = 0;
    for k in j.get("keys").and_then(Value::as_array).into_iter().flatten() {
        let k = k.as_str().unwrap_or("");
        actions += 1;
        let result = match k.strip_prefix("text:") {
            Some(text) => hallway_tui::answer(&mut host, "ui.text", &serde_json::json!({"text": text}), (120, 32)).map(|_| ()),
            None => {
                let key = hallway_tui::parse_key(k).ok_or_else(|| (actions, format!("unknown key {k}")))?;
                hallway_tui::press(&mut host, key).map(|_| ())
            }
        };
        result.map_err(|e| (actions, format!("key {k}: {e}")))?;
    }
    let state = host.session.inspect();
    for e in j.get("expect").and_then(Value::as_array).into_iter().flatten() {
        check(&state, e).map_err(|m| (actions, m))?;
    }
    Ok(actions)
}

/// Run every journey in `dir`, in file-name order.
pub(crate) fn run_dir(dir: &Path) -> Result<Vec<Outcome>, String> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let mut out = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let j: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = j.get("name").and_then(Value::as_str).unwrap_or("?").to_string();
        let budget = j.get("budget").and_then(Value::as_u64).and_then(|b| usize::try_from(b).ok()).unwrap_or(0);
        let (actions, failure) = match run_one(&j) {
            Ok(a) => (a, None),
            Err((a, e)) => (a, Some(e)),
        };
        out.push(Outcome { name, file: path.display().to_string(), actions, budget, failure });
    }
    Ok(out)
}
