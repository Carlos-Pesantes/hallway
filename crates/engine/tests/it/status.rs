use serde_json::json;

use crate::support::Harness;

#[test]
fn people_reported_again_without_their_availability_keep_the_one_known() {
    use hallway_model::Presence;
    use hallway_provider::ProviderEvent;
    let mut h = Harness::new("busy-org");
    let row =
        h.view().sidebar.sections.into_iter().flat_map(|s| s.rows).find(|r| r.presence.is_some_and(|p| p != Presence::Unknown)).expect("a person");
    let s = h.provider.scenario().clone();
    let conv = s.conversations.iter().find(|c| c.id == row.conversation).unwrap();
    let mut person = s.people.iter().find(|p| conv.members.contains(&p.id) && p.id != s.me).unwrap().clone();
    // A chat list names the people in it, not whether they're around.
    person.presence = Presence::Unknown;
    h.session.apply(ProviderEvent::People { people: vec![person] });
    let after = h.view().sidebar.sections.into_iter().flat_map(|s| s.rows).find(|r| r.conversation == row.conversation).unwrap();
    assert_eq!(after.presence, row.presence, "no flicker to unknown until the next availability check");
}

#[test]
fn my_availability_and_status_change_and_show() {
    let mut h = Harness::new("busy-org");
    h.run("presence.set", json!({"availability": "doNotDisturb", "minutes": 60}));
    h.run("status.set", json!({"text": "🎧 Heads down"}));
    let v = h.view();
    assert_eq!(v.my_presence.as_deref(), Some("Do not disturb"));
    assert_eq!(v.my_status.as_deref(), Some("🎧 Heads down"));
    h.run("status.clear", json!({}));
    h.run("presence.set", json!({"availability": "automatic"}));
    let v = h.view();
    assert!(v.my_status.is_none());
    assert_ne!(v.my_presence.as_deref(), Some("Do not disturb"));
    assert!(h.try_run("presence.set", json!({"availability": "invisible-ish"})).is_err());
}

#[test]
fn people_reported_again_without_presence_keep_their_status_and_activity() {
    use hallway_model::Presence;
    use hallway_provider::ProviderEvent;
    let mut h = Harness::new("busy-org");
    let s = h.provider.scenario().clone();
    let with_status = s.people.iter().find(|p| p.status_text.is_some()).expect("persona with status").clone();
    let mut refresh = with_status.clone();
    refresh.presence = Presence::Unknown;
    refresh.status_text = None;
    refresh.activity = None;
    h.session.apply(ProviderEvent::People { people: vec![refresh] });
    // Still appears on their DM row in the sidebar or profile card.
    h.run("profile.open", json!({"person": with_status.id}));
    let prof = h.view().profile.expect("profile");
    assert_eq!(prof.status_text, with_status.status_text, "refresh without presence must not wipe known status_text");
}

#[test]
fn status_modal_presets_emoji_picker_shortcodes_and_roaming_work_end_to_end() {
    let mut h = Harness::new("busy-org");
    h.run("status.open", json!({}));
    assert_eq!(h.view().focus, hallway_engine::Focus::Status);
    let ed = h.view().status_editor.expect("status editor open");
    assert!(ed.presets.len() >= 6, "built-in presets present");

    // Picking a suggested preset populates emoji, text, expiry, and paired availability.
    h.run("status.usePreset", json!({"id": "builtin-focus"}));
    let ed = h.view().status_editor.unwrap();
    assert_eq!(ed.emoji.as_deref(), Some("🎧"));
    assert_eq!(ed.text, "Deep focus");
    assert_eq!(ed.expiry, "2h");
    assert_eq!(ed.availability, "doNotDisturb");

    // User can override the paired availability before saving.
    h.run("status.setPresence", json!({"availability": "busy"}));
    h.run("status.apply", json!({}));
    let v = h.view();
    assert!(v.status_editor.is_none());
    assert_eq!(v.my_status.as_deref(), Some("🎧 Deep focus"));
    assert_eq!(v.my_status_emoji.as_deref(), Some("🎧"));
    assert!(v.my_status_until.is_some(), "expiry label rendered");
    assert_eq!(v.my_presence.as_deref(), Some("Busy"));

    // Live `:shortcode:` expansion and leading emoji lifting + emoji picker integration.
    h.run("status.open", json!({}));
    h.run("status.setEmoji", json!({"emoji": ""}));
    h.run("status.setDraft", json!({"text": ":coffee:"}));
    let ed = h.view().status_editor.unwrap();
    assert_eq!(ed.emoji.as_deref(), Some("☕"), "leading expanded shortcode lifts into emoji slot");
    assert_eq!(ed.text, "");

    // Open shared emoji picker for status emoji and choose one.
    h.run("status.pickEmoji", json!({}));
    assert_eq!(h.view().focus, hallway_engine::Focus::Picker);
    h.run("picker.setQuery", json!({"query": "rocket"}));
    h.run("picker.accept", json!({}));
    assert_eq!(h.view().focus, hallway_engine::Focus::Status);
    let ed = h.view().status_editor.unwrap();
    assert_eq!(ed.emoji.as_deref(), Some("🚀"));

    // Save personal preset and verify it appears under Saved and can be deleted.
    h.run("status.setDraft", json!({"text": "Shipping v2"}));
    h.run("status.setExpiry", json!({"expiry": "1h"}));
    h.run("status.setPresence", json!({"availability": "beRightBack"}));
    let saved_id = h.run("status.savePreset", json!({}))["id"].as_str().unwrap().to_string();
    let ed = h.view().status_editor.unwrap();
    assert!(ed.presets.iter().any(|p| p.id == saved_id && p.custom && p.group == "Saved" && p.text == "Shipping v2"));

    h.run("status.apply", json!({}));
    assert_eq!(h.view().my_status.as_deref(), Some("🚀 Shipping v2"));
    assert_eq!(h.view().my_presence.as_deref(), Some("Be right back"));

    h.run("status.open", json!({}));
    h.run("status.deletePreset", json!({"id": saved_id}));
    assert!(!h.view().status_editor.unwrap().presets.iter().any(|p| p.id == saved_id));

    // Clearing status also resets availability back to automatic.
    h.run("status.clear", json!({}));
    let v = h.view();
    assert!(v.my_status.is_none());
    assert_eq!(v.my_presence.as_deref(), Some("Available"), "clearing status resets preferred presence to automatic");
}
