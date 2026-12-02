//! What loads when: conversations the summary calls read wait until they are opened.

use hallway_model::{ConversationId, Message, MessageId, Person, PersonId, Presence};
use hallway_provider::ProviderEvent;

use crate::support::Harness;

#[test]
fn read_conversations_load_when_opened_and_unread_ones_at_once() {
    let mut h = Harness::new("busy-org");
    let v = h.view();
    let rows: Vec<_> = v.sidebar.sections.iter().flat_map(|s| s.rows.clone()).collect();
    let read = rows.iter().find(|r| r.unread == 0 && !r.selected).expect("a read conversation").conversation.clone();
    let unread = rows.iter().find(|r| r.unread > 0).expect("an unread conversation").conversation.clone();
    assert!(h.session.messages(unread.as_str(), 50).is_some_and(|m| !m.is_empty()), "unread ones are loaded at start");
    assert!(h.session.messages(read.as_str(), 50).is_some_and(|m| m.is_empty()), "read ones wait");
    h.open(read.as_str());
    assert!(h.session.messages(read.as_str(), 50).is_some_and(|m| !m.is_empty()), "opening loads it");
}

#[test]
fn people_learned_later_are_named_not_shown_as_ids() {
    let mut h = Harness::new("new-user");
    let conv = h.view().timeline.expect("a conversation is open").conversation;
    let stranger = PersonId::new("someone-new");
    let message = Message {
        id: MessageId::new("m-stranger"),
        conversation: ConversationId::new(conv.as_str()),
        author: stranger.clone(),
        sent: h.provider.scenario().now,
        body: "hello from outside".into(),
        reply_to: None,
        quotes: None,
        mentions: Vec::new(),
        channel_mentions: Vec::new(),
        reactions: Vec::new(),
        images: Vec::new(),
        attachments: Vec::new(),
        edited: false,
        deleted: false,
        web_url: None,
        call_event: None,
    };
    h.session.apply(ProviderEvent::MessagePosted { message, client_ref: None });
    assert!(serde_json::to_string(&h.view()).unwrap().contains("someone-new"), "before: only the id is known");
    let person = Person {
        id: stranger,
        display_name: "Wren Okoro".into(),
        presence: Presence::Unknown,
        activity: None,
        status_text: None,
        status_expires_at: None,
        photo: None,
        email: None,
    };
    h.session.apply(ProviderEvent::People { people: vec![person] });
    let after = serde_json::to_string(&h.view()).unwrap();
    assert!(after.contains("Wren Okoro"));
}
