use hallway_fixtures::Scenario;
use serde_json::json;

use crate::support::Harness;

/// A word from a message in a conversation that start-up didn't load, and who wrote it.
fn unloaded_target(h: &Harness) -> (String, String, String) {
    let s = h.provider.scenario();
    let view = h.view();
    let open = view.timeline.map(|t| t.conversation.to_string()).unwrap_or_default();
    let m = s
        .messages
        .iter()
        .rev()
        .find(|m| m.conversation.as_str() != open && m.reply_to.is_none() && m.body.split_whitespace().count() > 3)
        .expect("busy-org has messages elsewhere");
    let word = m.body.split_whitespace().rfind(|w| w.len() > 5 && w.chars().all(char::is_alphabetic)).unwrap_or("the").to_lowercase();
    let author = s.people.iter().find(|p| p.id == m.author).map(|p| p.display_name.clone()).unwrap();
    (m.id.to_string(), word, author)
}

#[test]
fn search_finds_messages_in_conversations_never_opened_and_goes_to_them() {
    let mut h = Harness::new("busy-org");
    let (id, word, author) = unloaded_target(&h);
    let first = author.split_whitespace().next().unwrap().to_string();
    h.run("search.open", json!({"query": format!("{word} from:@{first}")}));
    let v = h.view();
    let sv = v.search.expect("search is open");
    assert!(!sv.loading, "the provider answered");
    let i = sv.results.iter().position(|r| r.message.as_str() == id).expect("the message is found");
    assert!(sv.results.iter().all(|r| r.author.to_lowercase().contains(&first.to_lowercase())), "from: narrows to one author");
    h.run("search.accept", json!({"index": i}));
    let v = h.view();
    assert!(v.search.is_none());
    let tl = v.timeline.unwrap();
    assert!(tl.rows.iter().any(|r| matches!(r, hallway_engine::TimelineRow::Message(m) if m.id.as_str() == id && m.selected)), "the cursor is on it");
}

#[test]
fn without_a_searching_provider_search_covers_loaded_messages_and_says_so() {
    let mut s = Scenario::load("busy-org").unwrap();
    s.capabilities.retain(|c| *c != hallway_provider::Capability::Search);
    let mut h = Harness::with(s);
    let open = h.view().timeline.unwrap();
    let loaded_word = open
        .rows
        .iter()
        .find_map(|r| {
            if let hallway_engine::TimelineRow::Message(m) = r {
                m.body.split_whitespace().find(|w| w.len() > 4).map(str::to_lowercase)
            } else {
                None
            }
        })
        .unwrap();
    h.run("search.open", json!({"query": loaded_word}));
    let sv = h.view().search.unwrap();
    assert!(!sv.results.is_empty(), "loaded messages are found");
    assert!(sv.note.is_some_and(|n| n.contains("loaded")), "and it says it searched only those");
}

#[test]
fn modifiers_it_doesnt_know_are_named_not_silently_dropped() {
    let mut h = Harness::new("busy-org");
    h.run("search.open", json!({"query": "kiln has:unicorns"}));
    assert!(h.view().search.unwrap().note.is_some_and(|n| n.contains("has:unicorns")));
}
