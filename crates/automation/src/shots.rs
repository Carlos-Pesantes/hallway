//! The reviewed states: every persona in its main states. The terminal shots (text) and the
//! desktop shots (PNG) both come from this list, so reviewers compare the same states.

use hallway_fixtures::Scenario;
use serde_json::{Value, json};

use crate::Host;

/// One reviewed state: its name, the steps that reach it from a fresh session, and the size in
/// terminal cells (the desktop scales it).
pub struct Shot {
    pub name: &'static str,
    pub steps: Vec<(String, Value)>,
    pub size: (u16, u16),
}

fn step(id: &str, params: Value) -> (String, Value) {
    (id.to_string(), params)
}

/// The states shot for `scenario`.
pub fn shots_for(scenario: &Scenario) -> Vec<Shot> {
    let mut shots = vec![
        Shot { name: "home", steps: vec![], size: (120, 32) },
        Shot { name: "quick-switcher", steps: vec![step("nav.quickSwitch", json!({"query": "de"}))], size: (120, 32) },
        Shot { name: "narrow", steps: vec![], size: (60, 24) },
        Shot { name: "sidebar-focus-narrow", steps: vec![step("focus.set", json!({"pane": "sidebar"}))], size: (60, 24) },
        Shot { name: "wide", steps: vec![], size: (200, 50) },
        Shot { name: "browse-channels", steps: vec![step("browse.open", json!({})), step("browse.move", json!({"delta": 3}))], size: (120, 32) },
        Shot { name: "chat-history", steps: vec![step("browse.open", json!({"kind": "chats"}))], size: (120, 32) },
        Shot {
            name: "chat-history-search",
            steps: vec![step("browse.open", json!({"kind": "chats"})), step("browse.setQuery", json!({"query": "de"}))],
            size: (120, 32),
        },
        Shot { name: "meetings-history", steps: vec![step("browse.open", json!({"kind": "meetings"}))], size: (120, 32) },
        Shot {
            name: "emoji-picker",
            steps: vec![
                step("emoji.skinTone", json!({"tone": 3})),
                step("timeline.move", json!({"delta": -1})),
                step("react.pick", json!({})),
                step("picker.setQuery", json!({"query": "hand"})),
            ],
            size: (120, 32),
        },
        Shot {
            name: "two-in-a-row",
            steps: vec![
                step("chat.send", json!({"text": "First of two, with its name"})),
                step("chat.send", json!({"text": "Second of two, under it"})),
            ],
            size: (120, 32),
        },
        Shot {
            name: "emoji-suggestions",
            steps: vec![step("focus.set", json!({"pane": "composer"})), step("composer.setText", json!({"text": "Great work :ta"}))],
            size: (120, 32),
        },
        Shot { name: "status-editor", steps: vec![step("status.open", json!({})), step("status.usePreset", json!({"index": 0}))], size: (120, 32) },
        Shot {
            name: "rich-composer",
            steps: vec![
                step(
                    "chat.send",
                    json!({
                        "text": "## Release checklist\n\n| Area | Owner | Status |\n| --- | --- | --- |\n| Graph sync | Sam Rivera | Ready |\n| Rich composer | Ada Ashgrove | Shipped |\n| Markdown viewer | Luca Northcote | Ready |"
                    }),
                ),
                step("focus.set", json!({"pane": "composer"})),
                step(
                    "composer.setText",
                    json!({
                        "text": "Ready for **v0.9** — verified `cargo xtask ci` and updated the [release notes](https://example.com/notes):\n> Teammates on official Teams see ordinary formatted HTML.\n- Clean hidden markers with _live preview_\n- Drag-and-drop or paste images straight into the draft"
                    }),
                ),
            ],
            size: (120, 32),
        },
    ];
    if let Some(reply) = scenario.messages.iter().find(|m| m.reply_to.is_some()) {
        shots.push(Shot {
            name: "thread",
            steps: vec![step("nav.select", json!({"conversation": reply.conversation})), step("thread.open", json!({"message": reply.reply_to}))],
            size: (120, 32),
        });
    }
    if !scenario.fail_once.is_empty() {
        shots.push(Shot {
            name: "failed-send",
            steps: vec![step("composer.setText", json!({"text": "Hello?"})), step("composer.send", json!({}))],
            size: (120, 32),
        });
    }
    if let Some((conv, img)) = scenario
        .messages
        .iter()
        .flat_map(|m| m.images.iter().map(move |i| (&m.conversation, i)))
        .find(|(_, i)| i.link.is_some())
        .or_else(|| scenario.messages.iter().find_map(|m| m.images.first().map(|i| (&m.conversation, i))))
    {
        shots.push(Shot {
            name: "picture-viewer",
            steps: vec![step("nav.select", json!({"conversation": conv})), step("image.open", json!({"image": img.id}))],
            size: (120, 32),
        });
    }
    shots
}

/// A fresh host on `scenario` with `shot`'s steps run.
///
/// # Errors
/// The first step that was refused.
pub fn host_for(scenario: &Scenario, shot: &Shot) -> Result<Host, String> {
    let mut host = Host::from_scenario(scenario.clone());
    for (id, params) in &shot.steps {
        host.execute(id, params).map_err(|e| format!("{} {}: {id}: {e}", scenario.name, shot.name))?;
    }
    Ok(host)
}
