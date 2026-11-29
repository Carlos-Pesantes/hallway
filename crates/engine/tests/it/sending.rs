use hallway_engine::TimelineRow;
use serde_json::json;

use crate::support::{Harness, message_bodies};

#[test]
fn sent_message_appears_once_and_the_draft_clears() {
    let mut h = Harness::new("new-user");
    h.run("composer.setText", json!({"text": "Hi everyone!"}));
    assert_eq!(h.view().composer.unwrap().draft, "Hi everyone!");
    h.run("composer.send", json!({}));
    let v = h.view();
    assert_eq!(v.composer.as_ref().unwrap().draft, "");
    let bodies = message_bodies(&v);
    assert_eq!(bodies.iter().filter(|b| *b == "Hi everyone!").count(), 1);
}

#[test]
fn a_failed_send_stays_visible_as_failed_and_says_why() {
    let mut h = Harness::new("flaky-network");
    h.run("composer.setText", json!({"text": "first try"}));
    h.run("composer.send", json!({}));
    let v = h.view();
    let failed = v.timeline.unwrap().rows.into_iter().find_map(|r| match r {
        TimelineRow::Message(m) if m.body == "first try" => Some(m),
        _ => None,
    });
    let failed = failed.expect("the message stays on screen");
    assert!(failed.pending && failed.failed.is_some());
    assert!(v.notice.unwrap().contains("not sent"));
    // The network is back: the next send goes through.
    h.run("chat.send", json!({"text": "second try"}));
    assert!(message_bodies(&h.view()).iter().any(|b| b == "second try"));
}

#[test]
fn empty_drafts_are_not_sent() {
    let mut h = Harness::new("new-user");
    h.run("composer.setText", json!({"text": "   "}));
    assert!(h.try_run("composer.send", json!({})).is_err());
}

#[test]
fn reacting_toggles_my_reaction() {
    let mut h = Harness::new("new-user");
    h.run("timeline.move", json!({"delta": -1}));
    h.run("chat.react", json!({"emoji": "👍"}));
    let count = |h: &Harness| -> usize {
        h.view()
            .timeline
            .unwrap()
            .rows
            .iter()
            .filter_map(|r| match r {
                TimelineRow::Message(m) => Some(m.reactions.iter().filter(|r| r.mine).count()),
                _ => None,
            })
            .sum()
    };
    assert_eq!(count(&h), 1);
    h.run("chat.react", json!({"emoji": "👍"}));
    assert_eq!(count(&h), 0);
}

#[test]
fn author_runs_group_into_continuations() {
    let mut h = Harness::new("new-user");
    h.run("chat.send", json!({"text": "one"}));
    h.run("chat.send", json!({"text": "two"}));
    let rows = h.view().timeline.unwrap().rows;
    let two = rows.iter().find_map(|r| match r {
        TimelineRow::Message(m) if m.body == "two" => Some(m.clone()),
        _ => None,
    });
    assert!(two.unwrap().continuation);
}

fn failed_of(h: &Harness, body: &str) -> Option<hallway_engine::MessageRow> {
    h.view().timeline.unwrap().rows.into_iter().find_map(|r| match r {
        TimelineRow::Message(m) if m.body == body => Some(*m),
        _ => None,
    })
}

#[test]
fn a_failed_message_can_be_sent_again_once_and_lands_once() {
    let mut h = Harness::new("flaky-network");
    h.run("chat.send", json!({"text": "try me"}));
    assert!(failed_of(&h, "try me").is_some_and(|m| m.failed.is_some()));
    h.run("chat.retry", json!({}));
    let bodies = message_bodies(&h.view());
    assert_eq!(bodies.iter().filter(|b| *b == "try me").count(), 1, "sent, not doubled: {bodies:?}");
    assert!(failed_of(&h, "try me").is_some_and(|m| m.failed.is_none() && !m.pending));
    assert!(h.try_run("chat.retry", json!({})).is_err(), "nothing left to send again");
}

#[test]
fn discarding_a_failed_message_puts_its_words_back_in_the_draft() {
    let mut h = Harness::new("flaky-network");
    h.run("chat.send", json!({"text": "keep these words"}));
    let id = failed_of(&h, "keep these words").unwrap().id;
    h.run("chat.discard", json!({"message": id}));
    assert!(failed_of(&h, "keep these words").is_none());
    assert_eq!(h.view().composer.unwrap().draft, "keep these words");
}

fn b64(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[test]
fn a_shared_file_lands_once_with_its_name_and_a_link() {
    let mut h = Harness::new("new-user");
    h.run("chat.sendFile", json!({"name": "notes.txt", "data": b64(b"hello"), "text": "for later"}));
    let rows = h.view().timeline.unwrap().rows;
    let posted: Vec<_> = rows
        .iter()
        .filter_map(|r| if let TimelineRow::Message(m) = r { Some(m) } else { None })
        .filter(|m| {
            m.attachments
                .iter()
                .any(|a| matches!(a, hallway_model::Attachment::File { name, url, .. } if name == "notes.txt" && url.starts_with("https://")))
        })
        .collect();
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].body, "for later");
    assert!(!posted[0].pending);
}

#[test]
fn a_file_that_failed_to_share_is_shared_again_by_retry() {
    let mut s = hallway_fixtures::Scenario::load("new-user").unwrap();
    s.fail_once = vec!["sendFile".into()];
    let mut h = Harness::with(s);
    h.run("chat.sendFile", json!({"name": "plan.pdf", "data": b64(b"%PDF")}));
    assert!(h.view().notice.unwrap_or_default().contains("not sent"));
    h.run("chat.retry", json!({}));
    let shared = h.view().timeline.unwrap().rows.into_iter().any(|r| {
        matches!(r, TimelineRow::Message(m) if !m.pending && m.attachments.iter().any(|a| matches!(a, hallway_model::Attachment::File { name, .. } if name == "plan.pdf")))
    });
    assert!(shared, "the file itself went again, not just its text");
}

#[test]
fn file_names_and_contents_are_checked_before_anything_is_sent() {
    let mut h = Harness::new("new-user");
    assert!(h.try_run("chat.sendFile", json!({"name": "../x", "data": b64(b"x")})).is_err());
    assert!(h.try_run("chat.sendFile", json!({"name": "", "data": b64(b"x")})).is_err());
    assert!(h.try_run("chat.sendFile", json!({"name": "x.txt", "data": "%%% not base64"})).is_err());
    assert_eq!(h.session.queued(), 0);
}
