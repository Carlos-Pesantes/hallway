//! Messages that arrive while the person looks elsewhere.

use serde_json::json;

use crate::support::{Harness, unread_of};

#[test]
fn a_message_arriving_while_the_window_is_behind_waits_unread_until_the_person_is_back() {
    let mut h = Harness::new("busy-org");
    let open = h.view().timeline.expect("a conversation is open").conversation.to_string();
    let me = h.provider.scenario().me.clone();
    let mut m = h.provider.scenario().messages.iter().find(|m| m.conversation.as_str() == open).expect("it has messages").clone();
    m.id = hallway_model::MessageId::new("arrived-while-away");
    m.sent = h.provider.scenario().now + chrono::Duration::minutes(1);
    m.reply_to = None;
    m.author = h.provider.scenario().people.iter().find(|p| p.id != me).expect("someone else").id.clone();

    h.run("app.window", json!({"focused": false}));
    h.provider.arrive(m);
    h.session.settle(&mut h.provider);
    assert!(unread_of(&h.view(), &open) > 0, "not read while the window is behind another");

    h.run("app.window", json!({"focused": true}));
    assert_eq!(unread_of(&h.view(), &open), 0, "read once the person is back");
}

#[test]
fn reloading_messages_in_the_active_conversation_clears_unread_immediately() {
    let mut h = Harness::new("busy-org");
    let open = h.view().timeline.expect("a conversation is open").conversation;
    let me = h.provider.scenario().me.clone();
    let other = h.provider.scenario().people.iter().find(|p| p.id != me).expect("someone else").id.clone();
    let mut m = h.provider.scenario().messages.iter().find(|m| m.conversation == open).unwrap().clone();
    m.id = hallway_model::MessageId::new("reloaded-while-open");
    m.sent = h.provider.scenario().now + chrono::Duration::minutes(2);
    m.reply_to = None;
    m.author = other;

    // A full page reload (e.g. startup after saved copy or F5 sync) arrives while looking at `open`.
    h.session.apply(hallway_provider::ProviderEvent::Messages { conversation: open.clone(), messages: vec![m], complete: true });
    assert_eq!(unread_of(&h.view(), open.as_str()), 0, "new messages in the active window are immediately marked read");
}

#[test]
fn closing_a_reader_marks_messages_that_arrived_in_the_underlying_conversation_read() {
    let mut h = Harness::new("busy-org");
    let open = h.view().timeline.expect("a conversation is open").conversation;
    let me = h.provider.scenario().me.clone();
    let other = h.provider.scenario().people.iter().find(|p| p.id != me).expect("someone else").id.clone();
    let mut m = h.provider.scenario().messages.iter().find(|m| m.conversation == open).unwrap().clone();
    m.id = hallway_model::MessageId::new("arrived-behind-reader");
    m.sent = h.provider.scenario().now + chrono::Duration::minutes(2);
    m.reply_to = None;
    m.author = other;

    h.run("reader.open", json!({"kind": "unreads"}));
    h.provider.arrive(m);
    h.session.settle(&mut h.provider);
    assert!(unread_of(&h.view(), open.as_str()) > 0, "unread while hidden behind the Unreads reader");

    h.run("reader.close", json!({}));
    assert_eq!(unread_of(&h.view(), open.as_str()), 0, "marked read immediately upon returning to the active conversation");
}
