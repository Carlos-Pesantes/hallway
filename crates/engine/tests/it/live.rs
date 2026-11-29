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
