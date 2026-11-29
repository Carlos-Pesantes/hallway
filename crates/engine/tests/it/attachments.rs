use hallway_engine::TimelineRow;
use hallway_model::Attachment;
use serde_json::json;

use crate::support::Harness;

/// A conversation in busy-org whose newest post carries a file or a card.
fn with(h: &Harness, file: bool) -> (String, String) {
    let m = h
        .provider
        .scenario()
        .messages
        .iter()
        .find(|m| m.attachments.iter().any(|a| matches!(a, Attachment::File { .. }) == file))
        .expect("busy-org has files and cards");
    (m.conversation.to_string(), m.id.to_string())
}

#[test]
fn files_and_cards_show_in_the_timeline_and_open_through_the_front_end() {
    let mut h = Harness::new("busy-org");
    for file in [true, false] {
        let (conv, id) = with(&h, file);
        h.open(&conv);
        let shown = h
            .view()
            .timeline
            .unwrap()
            .rows
            .into_iter()
            .any(|r| matches!(r, TimelineRow::Message(m) if m.id.as_str() == id && !m.attachments.is_empty()));
        assert!(shown);
        // In the browser: on a message that also has a picture, chat.open alone shows the picture.
        h.run("chat.open", json!({"message": id, "browser": true}));
        let opened = h.session.take_opened();
        assert_eq!(opened.len(), 1);
        assert!(opened[0].starts_with("https://"));
        assert!(h.session.take_opened().is_empty(), "handed over once");
    }
}

#[test]
fn only_https_links_open() {
    let mut h = Harness::new("new-user");
    assert!(h.try_run("link.open", json!({"url": "file:///etc/passwd"})).is_err());
    assert!(h.try_run("link.open", json!({"url": "javascript:alert(1)"})).is_err());
    assert!(h.try_run("link.open", json!({"url": "https://example.com/a b"})).is_err());
    h.run("link.open", json!({"url": "https://example.com/ok"}));
    assert_eq!(h.session.take_opened(), vec!["https://example.com/ok".to_string()]);
    let welcome = h.view().timeline.unwrap().rows.into_iter().find_map(|r| if let TimelineRow::Message(m) = r { Some(m.id) } else { None }).unwrap();
    assert!(h.try_run("chat.open", json!({"message": welcome})).is_err(), "a message without links says so");
}
