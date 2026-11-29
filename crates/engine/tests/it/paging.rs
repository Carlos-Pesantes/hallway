use serde_json::json;

use crate::support::{Harness, message_bodies};

#[test]
fn a_long_history_opens_with_its_newest_page_and_pages_back_on_request() {
    let mut h = Harness::new("big-org");
    h.open("t0c0");
    let total = h.provider.scenario().messages.iter().filter(|m| m.conversation.as_str() == "t0c0").count();
    let first = message_bodies(&h.view()).len();
    let t = h.view().timeline.unwrap();
    assert!(first > 0 && first < total && t.more, "{first} of {total} first");
    h.run("timeline.loadOlder", json!({}));
    let second = message_bodies(&h.view()).len();
    assert!(second > first, "an earlier page arrived: {first} then {second}");
    while h.view().timeline.unwrap().more {
        h.run("timeline.loadOlder", json!({}));
    }
    assert_eq!(message_bodies(&h.view()).len(), total, "every page, then no more");
    assert_eq!(h.run("timeline.loadOlder", json!({}))["asked"], false);
}

#[test]
fn moving_up_past_the_earliest_message_loads_the_page_before() {
    let mut h = Harness::new("big-org");
    h.open("t0c0");
    let first = message_bodies(&h.view()).len();
    h.run("focus.set", json!({"pane": "timeline"}));
    for _ in 0..=first {
        h.run("timeline.move", json!({"delta": -1}));
    }
    assert!(message_bodies(&h.view()).len() > first);
}
