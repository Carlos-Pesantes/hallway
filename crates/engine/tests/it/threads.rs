use hallway_engine::{Focus, TimelineRow};
use serde_json::json;

use crate::support::Harness;

fn channel_with_thread(h: &Harness) -> (String, String) {
    let s = h.provider.scenario();
    let reply = s.messages.iter().find(|m| m.reply_to.is_some()).unwrap();
    (reply.conversation.to_string(), reply.reply_to.clone().unwrap().to_string())
}

#[test]
fn replies_live_in_the_thread_panel_not_the_timeline() {
    let mut h = Harness::new("busy-org");
    let (conv, root) = channel_with_thread(&h);
    h.open(&conv);
    let v = h.view();
    let root_row = v.timeline.as_ref().unwrap().rows.iter().find_map(|r| match r {
        TimelineRow::Message(m) if m.id.as_str() == root => Some(m.clone()),
        _ => None,
    });
    let summary = root_row.unwrap().thread.expect("root shows a reply summary");
    h.run("thread.open", json!({"message": root}));
    let v = h.view();
    assert_eq!(v.focus, Focus::Thread);
    let thread = v.thread.unwrap();
    let replies = thread.replies.iter().filter(|r| matches!(r, TimelineRow::Message(_))).count();
    assert_eq!(replies, summary.replies);
}

#[test]
fn a_reply_from_the_thread_composer_lands_in_the_thread() {
    let mut h = Harness::new("busy-org");
    let (conv, root) = channel_with_thread(&h);
    h.open(&conv);
    h.run("thread.open", json!({"message": root}));
    let before = h.view().thread.unwrap().replies.len();
    h.run("composer.setText", json!({"text": "on it"}));
    h.run("composer.send", json!({}));
    let v = h.view();
    assert!(v.thread.as_ref().unwrap().replies.len() > before);
    assert!(!crate::support::message_bodies(&v).contains(&"on it".to_string()), "a thread reply stays out of the timeline");
}

#[test]
fn in_a_chat_reply_in_thread_quotes_instead() {
    let mut h = Harness::new("rtl-long-names");
    h.open("d0");
    h.run("timeline.move", json!({"delta": -1}));
    h.run("thread.open", json!({}));
    let v = h.view();
    assert!(v.thread.is_none());
    assert!(v.composer.as_ref().unwrap().quoting.is_some());
    h.run("composer.setText", json!({"text": "thank you!"}));
    h.run("composer.send", json!({}));
    let rows = h.view().timeline.unwrap().rows;
    let sent = rows.iter().find_map(|r| match r {
        TimelineRow::Message(m) if m.body == "thank you!" => Some(m.clone()),
        _ => None,
    });
    assert!(sent.unwrap().quote.is_some());
}
