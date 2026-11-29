//! Editing and deleting my own messages.

use hallway_engine::TimelineRow;
use hallway_fixtures::Scenario;
use serde_json::json;

use crate::support::Harness;

/// A conversation with a message I sent (its id and words), and one by someone else, opened.
fn with_mine(h: &mut Harness) -> (String, String, String, String) {
    let s = h.provider.scenario();
    let mine = s.messages.iter().rev().find(|m| m.author == s.me && !m.deleted && m.reply_to.is_none()).expect("I sent something").clone();
    let theirs = s.messages.iter().find(|m| m.conversation == mine.conversation && m.author != s.me).expect("someone else wrote there too").clone();
    let conv = mine.conversation.to_string();
    h.open(&conv);
    (conv, mine.id.to_string(), mine.body, theirs.id.to_string())
}

fn body_of(h: &Harness, id: &str) -> Option<String> {
    h.view().timeline?.rows.into_iter().find_map(|r| match r {
        TimelineRow::Message(m) if m.id.as_str() == id => Some(m.body),
        _ => None,
    })
}

#[test]
fn editing_puts_my_words_in_the_box_and_enter_saves_them() {
    let mut h = Harness::new("busy-org");
    let (_, id, words, _) = with_mine(&mut h);
    h.run("composer.setText", json!({"text": "half-written"}));
    h.run("chat.edit", json!({"message": id}));
    let c = h.view().composer.unwrap();
    assert!(c.editing && c.draft == words && c.target.starts_with("Editing"), "{c:?}");
    h.run("composer.setText", json!({"text": "Fixed the *typo*"}));
    h.run("composer.send", json!({}));
    assert_eq!(body_of(&h, &id).as_deref(), Some("Fixed the *typo*"));
    let row = h
        .view()
        .timeline
        .unwrap()
        .rows
        .into_iter()
        .find_map(|r| if let TimelineRow::Message(m) = r { (m.id.as_str() == id).then_some(m) } else { None });
    assert!(row.is_some_and(|m| m.edited), "shown as edited");
    let c = h.view().composer.unwrap();
    assert!(!c.editing && c.draft == "half-written", "the draft I had comes back: {c:?}");
}

#[test]
fn only_my_own_messages_can_be_changed() {
    let mut h = Harness::new("busy-org");
    let (_, _, _, theirs) = with_mine(&mut h);
    for cmd in ["chat.edit", "chat.delete"] {
        let e = h.try_run(cmd, json!({"message": theirs})).unwrap_err();
        assert!(e.contains("you sent"), "{cmd}: {e}");
    }
}

#[test]
fn deleting_asks_first_and_keeping_changes_nothing() {
    let mut h = Harness::new("busy-org");
    let (_, id, words, _) = with_mine(&mut h);
    h.run("chat.delete", json!({"message": id}));
    assert!(h.view().confirm.is_some_and(|q| q.question.starts_with("Delete")), "asks");
    h.run("chat.cancelDelete", json!({}));
    assert!(h.view().confirm.is_none());
    assert_eq!(body_of(&h, &id), Some(words));
    h.run("chat.delete", json!({"message": id, "confirm": true}));
    assert_eq!(body_of(&h, &id).as_deref(), Some("This message was deleted."));
}

#[test]
fn an_edit_that_fails_goes_back_in_the_box_to_try_again() {
    let mut scenario = Scenario::load("busy-org").unwrap();
    scenario.fail_once = vec!["editMessage".into()];
    let mut h = Harness::with(scenario);
    let (_, id, words, _) = with_mine(&mut h);
    h.run("chat.edit", json!({"message": id}));
    h.run("composer.setText", json!({"text": "second thoughts"}));
    h.run("composer.send", json!({}));
    let c = h.view().composer.unwrap();
    assert!(c.editing && c.draft == "second thoughts", "back in the box: {c:?}");
    assert!(h.view().notice.is_some_and(|n| n.contains("wasn't saved")));
    assert_eq!(body_of(&h, &id), Some(words), "the message is as it was");
    h.run("composer.send", json!({}));
    assert_eq!(body_of(&h, &id).as_deref(), Some("second thoughts"), "Enter tries again");
}
