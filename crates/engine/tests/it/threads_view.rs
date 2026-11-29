//! The Threads reader: channel threads the person is in, read where they are.

use chrono::Duration;
use hallway_engine::TimelineRow;
use hallway_model::{Message, MessageId, PersonId};
use hallway_provider::ProviderEvent;
use serde_json::json;

use crate::support::Harness;

fn threads_entry(h: &Harness) -> usize {
    h.view().sidebar.shortcuts.into_iter().find(|x| x.label == "Threads").expect("Threads leads the sidebar").new
}

#[test]
fn a_thread_i_replied_to_shows_in_threads_and_a_new_reply_there_stands_out_until_i_look() {
    let mut h = Harness::new("busy-org");
    // A channel post with a thread, in a channel opened here.
    let s = h.provider.scenario().clone();
    let root = s
        .messages
        .iter()
        .find(|m| m.reply_to.is_none() && m.conversation.as_str().starts_with("t0c") && s.messages.iter().any(|r| r.reply_to.as_ref() == Some(&m.id)))
        .expect("a thread")
        .clone();
    h.open(root.conversation.as_str());
    h.run("chat.send", json!({"text": "count me in", "replyTo": root.id}));
    h.run("reader.open", json!({"kind": "threads"}));
    let r = h.view().reader.expect("the Threads reader");
    let block = r.blocks.iter().find(|b| b.thread.as_ref() == Some(&root.id)).expect("the thread I replied to is listed").clone();
    assert!(!block.detail.contains("new"), "nothing new: the newest reply is mine");
    h.run("reader.close", json!({}));

    // Someone else replies.
    let someone = s.people.iter().find(|p| p.id != s.me).unwrap().id.clone();
    let mut reply = root.clone();
    reply.id = MessageId::new("new-reply");
    reply.reply_to = Some(root.id.clone());
    reply.author = PersonId::new(someone.as_str());
    reply.sent = s.now + Duration::minutes(5);
    reply.body = "see you there".into();
    h.provider.arrive(reply);
    h.session.settle(&mut h.provider);
    assert_eq!(threads_entry(&h), 1, "one thread has something new");

    h.run("reader.open", json!({"kind": "threads"}));
    let r = h.view().reader.unwrap();
    let first = &r.blocks[0];
    assert_eq!(first.thread.as_ref(), Some(&root.id), "the thread with something new comes first");
    assert!(first.detail.contains("1 new reply"), "{}", first.detail);
    let bodies: Vec<String> = first.rows.iter().filter_map(|x| if let TimelineRow::Message(m) = x { Some(m.body.clone()) } else { None }).collect();
    assert_eq!(bodies.first(), Some(&root.body), "how the thread started");
    assert!(bodies.contains(&"see you there".to_string()), "and what's new, read right here");

    // Marked read here: nothing new any more, and nothing opened.
    h.run("reader.markRead", json!({}));
    assert_eq!(threads_entry(&h), 0, "looked at: nothing new any more");
    assert!(h.view().thread.is_none());

    // Going to it opens the thread.
    h.run("reader.go", json!({"index": 0}));
    assert!(h.view().thread.is_some_and(|t| t.root.id == root.id), "and Enter opens the thread");
}

/// A channel thread in busy-org that I reply to, then someone else replies to five minutes
/// later: the thread has something new.
fn thread_with_a_new_reply(h: &mut Harness) -> Message {
    let s = h.provider.scenario().clone();
    let root = s
        .messages
        .iter()
        .find(|m| m.reply_to.is_none() && m.conversation.as_str().starts_with("t0c") && s.messages.iter().any(|r| r.reply_to.as_ref() == Some(&m.id)))
        .expect("a thread")
        .clone();
    h.open(root.conversation.as_str());
    h.run("chat.send", json!({"text": "count me in", "replyTo": root.id}));
    let mut reply = root.clone();
    reply.id = MessageId::new("new-reply");
    reply.reply_to = Some(root.id.clone());
    reply.author = s.people.iter().find(|p| p.id != s.me).unwrap().id.clone();
    reply.sent = s.now + Duration::minutes(5);
    reply.body = "see you there".into();
    h.provider.arrive(reply);
    h.session.settle(&mut h.provider);
    assert_eq!(threads_entry(h), 1, "one thread has something new");
    root
}

#[test]
fn a_thread_looked_at_stays_seen_on_another_device_and_replies_from_before_threads_were_followed_are_not_new() {
    let mut here = Harness::new("busy-org");
    thread_with_a_new_reply(&mut here);
    here.run("reader.open", json!({"kind": "threads"}));
    here.run("reader.markRead", json!({}));
    here.session.settle(&mut here.provider);
    let kept = here.provider.settings().cloned().expect("settings kept with the account");

    // Another device, with the same new reply: the look kept with the account counts there.
    let mut there = Harness::new("busy-org");
    thread_with_a_new_reply(&mut there);
    there.session.apply(ProviderEvent::Settings { settings: Some(kept) });
    assert_eq!(threads_entry(&there), 0, "looked at on the other device: nothing new");

    // Followed only from after the reply came (Graph keeps no read state for channels): not new.
    let mut later = Harness::new("busy-org");
    let s = later.provider.scenario().clone();
    thread_with_a_new_reply(&mut later);
    let from = (s.now + Duration::minutes(10)).to_rfc3339();
    later.session.apply(ProviderEvent::Settings { settings: Some(json!({"version": 1, "threadsFrom": from})) });
    assert_eq!(threads_entry(&later), 0, "a reply from before threads were followed isn't new");
    later.run("reader.open", json!({"kind": "threads"}));
    let block = later.view().reader.unwrap().blocks.into_iter().next().expect("the thread is still listed");
    assert!(!block.detail.contains("new"), "{}", block.detail);
    assert!(!block.detail.contains(&block.title), "the heading isn't repeated: {}", block.detail);
}
