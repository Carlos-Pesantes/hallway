//! Acting on a message: its buttons, the emoji picker, and marking unread from it.

use hallway_engine::{Focus, MessageRow, TimelineRow};
use hallway_model::MessageId;
use serde_json::json;

use crate::support::{Harness, unread_of};

fn selected(h: &Harness) -> MessageRow {
    h.view()
        .timeline
        .unwrap()
        .rows
        .into_iter()
        .find_map(|r| match r {
            TimelineRow::Message(m) if m.selected => Some(*m),
            _ => None,
        })
        .expect("a selected message")
}

#[test]
fn a_reaction_is_chosen_in_the_picker_found_by_name_and_offered_first_next_time() {
    let mut h = Harness::new("new-user");
    h.run("timeline.move", json!({"delta": -1}));
    let m = selected(&h);
    let add = m.actions.iter().find(|a| a.command == "react.pick").expect("a button to add a reaction");
    let before = h.view().focus;
    h.run(&add.command, add.params.clone());
    assert_eq!(h.view().focus, Focus::Picker);
    let all = h.view().picker.unwrap().items.len();

    h.run("picker.setQuery", json!({"query": "tada"}));
    let found = h.view().picker.unwrap().items;
    assert!(found.len() < all && found.first().is_some_and(|i| i.emoji == "🎉"), "found by its name");
    h.run("picker.accept", json!({}));
    assert!(h.view().picker.is_none(), "it closes");
    assert_eq!(h.view().focus, before, "back where the keyboard was");
    assert!(selected(&h).reactions.iter().any(|r| r.emoji == "🎉" && r.mine), "and the message has my reaction");

    h.run("react.pick", json!({}));
    let p = h.view().picker.unwrap();
    assert!(p.recent >= 1 && p.items[0].emoji == "🎉", "the one used last comes first");
    h.run("picker.close", json!({}));
    h.session.settle(&mut h.provider);
    let kept = h.provider.settings().cloned().unwrap_or_default();
    assert_eq!(kept["recentEmoji"][0], "🎉", "kept with the account, for the other devices");
}

#[test]
fn marked_unread_from_a_message_a_chat_stays_unread_while_open_until_opened_again() {
    let mut h = Harness::new("busy-org");
    let s = h.provider.scenario().clone();
    let chat = s
        .conversations
        .iter()
        .find(|c| !c.is_channel() && !c.meeting && s.messages.iter().filter(|m| m.conversation == c.id).count() >= 3)
        .expect("a chat with a few messages")
        .id
        .clone();
    h.open(chat.as_str());
    assert_eq!(unread_of(&h.view(), chat.as_str()), 0, "opened: read");
    h.run("timeline.move", json!({"delta": -1}));
    h.run("timeline.move", json!({"delta": -1}));
    let from = selected(&h);
    let mark = from.actions.iter().find(|a| a.command == "chat.markUnread").expect("a button to mark unread");
    h.run(&mark.command, mark.params.clone());
    h.session.settle(&mut h.provider);
    let unread = unread_of(&h.view(), chat.as_str());
    assert!(unread > 0, "unread from that message on");
    let told = h.provider.scenario().conversations.iter().find(|c| c.id == chat).and_then(|c| c.last_read_at);
    assert!(told.is_some(), "the service heard, so other clients agree");

    // Something new while it is still open: it stays unread.
    let mut later = s.messages.iter().rev().find(|m| m.conversation == chat).unwrap().clone();
    later.id = MessageId::new("later");
    later.author = s.people.iter().find(|p| p.id != s.me).unwrap().id.clone();
    later.sent = s.now + chrono::Duration::minutes(3);
    later.body = "one more thing".into();
    h.provider.arrive(later);
    h.session.settle(&mut h.provider);
    assert!(unread_of(&h.view(), chat.as_str()) > unread, "still unread, and the new one counts");

    // Opened again: read.
    let other = s.conversations.iter().find(|c| c.id != chat && !c.meeting).unwrap().id.clone();
    h.open(other.as_str());
    h.open(chat.as_str());
    assert_eq!(unread_of(&h.view(), chat.as_str()), 0);
}
