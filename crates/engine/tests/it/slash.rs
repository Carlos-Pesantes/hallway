use hallway_engine::TimelineRow;
use serde_json::json;

use crate::support::{Harness, message_bodies};

fn type_and_send(h: &mut Harness, text: &str) -> Result<serde_json::Value, String> {
    h.run("composer.setText", json!({"text": text}));
    h.try_run("composer.send", json!({}))
}

#[test]
fn slash_commands_run_instead_of_being_sent() {
    let mut h = Harness::new("busy-org");
    let before = message_bodies(&h.view()).len();
    type_and_send(&mut h, "/status 🌴 Out for 2d").unwrap();
    type_and_send(&mut h, "/dnd for 1h").unwrap();
    let v = h.view();
    assert_eq!(v.my_status.as_deref(), Some("🌴 Out"));
    assert_eq!(v.my_presence.as_deref(), Some("Do not disturb"));
    assert_eq!(message_bodies(&v).len(), before, "nothing was posted");
    assert_eq!(v.composer.unwrap().draft, "", "the box empties");
    type_and_send(&mut h, "/remind me to check the kiln in 20m").unwrap();
    assert!(h.view().notice.is_some_and(|n| n.contains("check the kiln")));
    type_and_send(&mut h, "/search feedback").unwrap();
    assert!(h.view().search.is_some());
}

#[test]
fn unknown_commands_keep_the_draft_and_double_slash_sends_text() {
    let mut h = Harness::new("new-user");
    assert!(type_and_send(&mut h, "/frobnicate now").is_err());
    assert_eq!(h.view().composer.unwrap().draft, "/frobnicate now", "nothing typed is lost");
    type_and_send(&mut h, "//etc/hosts is the file").unwrap();
    assert!(message_bodies(&h.view()).iter().any(|b| b == "/etc/hosts is the file"));
    type_and_send(&mut h, "/shrug fine").unwrap();
    assert!(message_bodies(&h.view()).iter().any(|b| b.starts_with("fine ¯\\_(ツ)_/¯")));
}

#[test]
fn the_box_hints_while_a_command_is_typed() {
    let mut h = Harness::new("new-user");
    h.run("composer.setText", json!({"text": "/re"}));
    assert!(h.view().composer.unwrap().hint.is_some_and(|x| x.contains("/remind")));
}

#[test]
fn upload_by_path_is_left_to_the_host() {
    let mut h = Harness::new("new-user");
    type_and_send(&mut h, "/upload ~/notes.txt").unwrap();
    assert_eq!(h.session.take_file_requests(), vec!["~/notes.txt".to_string()]);
    let posted = h.view().timeline.unwrap().rows.iter().any(|r| matches!(r, TimelineRow::Message(m) if m.body.contains("upload")));
    assert!(!posted);
}

#[test]
fn slash_status_opens_editor_expands_shortcodes_and_supports_brb() {
    let mut h = Harness::new("busy-org");
    type_and_send(&mut h, "/status").unwrap();
    assert!(h.view().status_editor.is_some(), "bare /status opens the status modal");
    h.run("status.close", json!({}));

    type_and_send(&mut h, "/status :headphones: Deep work until 17:30").unwrap();
    let v = h.view();
    assert_eq!(v.my_status.as_deref(), Some("🎧 Deep work"));
    assert_eq!(v.my_status_emoji.as_deref(), Some("🎧"));
    assert!(v.my_status_until.is_some(), "until time parsed into expiry");

    type_and_send(&mut h, "/brb for 15m").unwrap();
    assert_eq!(h.view().my_presence.as_deref(), Some("Be right back"));

    type_and_send(&mut h, "/status clear").unwrap();
    assert!(h.view().my_status.is_none());
}
