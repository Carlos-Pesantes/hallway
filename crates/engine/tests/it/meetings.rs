use hallway_engine::TimelineRow;
use hallway_fixtures::Scenario;
use hallway_model::ConversationId;
use serde_json::json;

use crate::support::{Harness, message_bodies};

#[test]
fn a_new_meeting_opens_and_its_link_waits_in_the_box_to_be_shared() {
    let mut h = Harness::new("new-user");
    h.run("composer.setText", json!({"text": "/meet Kiln review"}));
    h.run("composer.send", json!({}));
    let opened = h.session.take_opened();
    assert_eq!(opened.len(), 1, "joining starts at once");
    let draft = h.view().composer.unwrap().draft;
    assert!(draft.starts_with("Kiln review: https://"), "{draft}");
    h.run("composer.send", json!({}));
    let shared = h.view().timeline.unwrap().rows.into_iter().any(|r| matches!(r, TimelineRow::Message(m) if m.meeting.is_some()));
    assert!(shared, "the posted link reads as a meeting");
    let bodies = message_bodies(&h.view());
    assert!(bodies.iter().any(|b| b.contains("Kiln review")));
}

#[test]
fn a_meeting_chat_and_a_meeting_link_both_join() {
    let mut s = Scenario::load("new-user").unwrap();
    let conv: ConversationId = s.conversations[0].id.clone();
    s.conversations[0].meeting_url = Some("https://teams.microsoft.com/l/meetup-join/19%3ameeting_x/0".into());
    let mut h = Harness::with(s);
    h.open(conv.as_str());
    assert!(h.view().timeline.unwrap().meeting.is_some());
    h.run("meeting.join", json!({}));
    assert!(h.session.take_opened()[0].contains("meetup-join"));
    let mut plain = Harness::new("busy-org");
    assert!(plain.try_run("meeting.join", json!({})).is_err(), "nothing to join says so");
}
