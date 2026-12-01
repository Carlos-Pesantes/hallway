//! Workspace tooling: `cargo xtask ci | layers | wasm | web | emoji`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::BTreeMap;
use std::process::{Command, ExitCode};

use serde_json::Value;

/// Each workspace crate's layer. A crate may depend only on crates of a lower layer (or the same
/// layer where listed in SAME_LAYER_OK).
const LAYERS: &[(&str, u8)] = &[
    ("hallway-model", 0),
    ("hallway-provider", 1),
    ("hallway-fixtures", 1),
    ("hallway-http", 1),
    ("hallway-relay-protocol", 1),
    ("hallway-auth", 2),
    ("hallway-graph", 3),
    ("hallway-net", 4),
    ("hallway-web", 4),
    ("hallway-notify", 4),
    ("hallway-engine", 5),
    ("hallway-automation", 5),
    ("hallway-control", 6),
    ("hallway-tui", 6),
    ("hallway-mcp", 6),
    ("hallway-settings", 6),
    ("hallway-cli", 7),
    ("hallway-tui-app", 7),
    ("hallway-ui-egui", 6),
    ("hallway-desktop", 7),
    ("hallway-web-app", 7),
    ("hallway-relay", 7),
];
const SAME_LAYER_OK: &[(&str, &str)] = &[
    ("hallway-fixtures", "hallway-provider"),
    ("hallway-automation", "hallway-engine"),
    ("hallway-mcp", "hallway-tui"),
    ("hallway-mcp", "hallway-control"),
    // The desktop answers `ui.render` with the terminal's text rendering of the same view.
    ("hallway-ui-egui", "hallway-tui"),
];
/// UI toolkits nothing below L6 may depend on.
const UI_CRATES: &[&str] = &["ratatui", "crossterm", "egui", "eframe", "winit", "wgpu"];
/// Crates that must build for wasm32-unknown-unknown (the web build).
const WASM_CRATES: &[&str] = &[
    "hallway-model",
    "hallway-provider",
    "hallway-fixtures",
    "hallway-http",
    "hallway-relay-protocol",
    "hallway-auth",
    "hallway-graph",
    "hallway-engine",
    "hallway-automation",
    "hallway-ui-egui",
    "hallway-web",
    "hallway-notify",
    "hallway-web-app",
];

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    let result = match task.as_str() {
        "layers" => layers(),
        "wasm" => wasm(),
        "ci" => ci(),
        "web" => web(),
        "emoji" => emoji(std::env::args().nth(2), std::env::args().nth(3)),
        _ => Err("usage: cargo xtask ci | layers | wasm | web | emoji <emoji.json> <commit>".to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask {task}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn cargo(args: &[&str]) -> Result<(), String> {
    eprintln!("» cargo {}", args.join(" "));
    let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())).args(args).status().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("cargo {} failed", args.join(" "))) }
}

fn metadata() -> Result<Value, String> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .map_err(|e| e.to_string())?;
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}

/// Every crate's dependencies respect the layers, and nothing below L6 uses a UI toolkit.
fn layers() -> Result<(), String> {
    let layer: BTreeMap<&str, u8> = LAYERS.iter().copied().collect();
    let meta = metadata()?;
    let mut problems = Vec::new();
    for pkg in meta["packages"].as_array().into_iter().flatten() {
        let name = pkg["name"].as_str().unwrap_or("");
        if name == "xtask" {
            continue;
        }
        let Some(&mine) = layer.get(name) else {
            problems.push(format!("{name} has no layer: add it to LAYERS in xtask/src/main.rs"));
            continue;
        };
        for dep in pkg["dependencies"].as_array().into_iter().flatten() {
            if dep["kind"].as_str() == Some("dev") {
                continue;
            }
            let d = dep["name"].as_str().unwrap_or("");
            if mine < 6 && UI_CRATES.contains(&d) {
                problems.push(format!("{name} (L{mine}) depends on UI toolkit {d}"));
            }
            if let Some(&theirs) = layer.get(d) {
                let same_ok = SAME_LAYER_OK.contains(&(name, d));
                if theirs > mine || (theirs == mine && !same_ok) {
                    problems.push(format!("{name} (L{mine}) depends on {d} (L{theirs})"));
                }
            }
        }
    }
    if problems.is_empty() {
        eprintln!("layers: ok");
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

/// The engine and below build for the web.
fn wasm() -> Result<(), String> {
    let installed = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("wasm32-unknown-unknown"));
    if !installed.unwrap_or(false) {
        return Err("the wasm32-unknown-unknown target is not installed (rustup target add wasm32-unknown-unknown); not checked".into());
    }
    let mut args = vec!["check", "--target", "wasm32-unknown-unknown"];
    for c in WASM_CRATES {
        args.push("-p");
        args.push(c);
    }
    cargo(&args)
}

/// The web build into `out/web` with Trunk (`cargo install trunk --locked`), which writes the
/// page's loader; serve that folder over HTTPS or from localhost (docs/web.md).
fn web() -> Result<(), String> {
    let status = Command::new("trunk")
        .current_dir("apps/hallway-web")
        .args(["build", "--release", "--public-url", "./", "--dist", "../../out/web", "index.html"])
        .status()
        .map_err(|e| format!("trunk: {e} (install it with `cargo install trunk --locked`)"))?;
    if status.success() { Ok(()) } else { Err("trunk build failed".into()) }
}

/// Where the generated emoji table goes.
const EMOJI_TABLE: &str = "crates/engine/src/emoji/table.rs";

/// The engine's emoji table from github/gemoji's `db/emoji.json` (MIT): every emoji with its
/// `:names:`, the words that find it and what it is, in gemoji's order.
fn emoji(path: Option<String>, commit: Option<String>) -> Result<(), String> {
    let (Some(path), Some(commit)) = (path, commit) else {
        return Err("usage: cargo xtask emoji <path to gemoji's db/emoji.json> <gemoji commit it came from>".into());
    };
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let list: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    let mut categories: Vec<String> = Vec::new();
    let mut rows = Vec::new();
    for e in list.as_array().ok_or("emoji.json is not a list")? {
        let field = |k: &str| e[k].as_str().unwrap_or_default().to_string();
        let words =
            |k: &str| e[k].as_array().into_iter().flatten().filter_map(Value::as_str).map(|s| format!("{s:?}")).collect::<Vec<_>>().join(", ");
        let category = field("category");
        let index = categories.iter().position(|c| *c == category).unwrap_or_else(|| {
            categories.push(category.clone());
            categories.len() - 1
        });
        rows.push(format!(
            "    Emoji {{ emoji: {:?}, names: &[{}], tags: &[{}], description: {:?}, category: {index}, tones: {} }},",
            field("emoji"),
            words("aliases"),
            words("tags"),
            field("description"),
            e["skin_tones"].as_bool().unwrap_or(false)
        ));
    }
    let out = format!(
        "//! Generated by `cargo xtask emoji` from github/gemoji's db/emoji.json (MIT, Copyright (c) 2019\n\
         //! GitHub, Inc.), commit {commit}. Do not edit; regenerate.\n\n\
         use super::Emoji;\n\n\
         /// The categories, in order.\n\
         pub(crate) const CATEGORIES: &[&str] = &[{}];\n\n\
         /// Every emoji, in gemoji's order.\n\
         pub(crate) const TABLE: &[Emoji] = &[\n{}\n];\n",
        categories.iter().map(|c| format!("{c:?}")).collect::<Vec<_>>().join(", "),
        rows.join("\n")
    );
    std::fs::write(EMOJI_TABLE, out).map_err(|e| format!("{EMOJI_TABLE}: {e}"))?;
    let status = Command::new("rustfmt").args(["--edition", "2024", EMOJI_TABLE]).status().map_err(|e| format!("rustfmt: {e}"))?;
    if !status.success() {
        return Err("rustfmt failed".into());
    }
    eprintln!("emoji: {} emoji in {EMOJI_TABLE}", rows.len());
    Ok(())
}

fn ci() -> Result<(), String> {
    cargo(&["fmt", "--all", "--check"])?;
    layers()?;
    cargo(&["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"])?;
    cargo(&["test", "--workspace"])?;
    match wasm() {
        Err(e) if e.contains("not installed") => eprintln!("wasm: skipped: {e}"),
        other => other?,
    }
    Ok(())
}
