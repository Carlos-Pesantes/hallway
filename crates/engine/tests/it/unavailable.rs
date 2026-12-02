use serde_json::json;

use crate::support::Harness;

#[test]
fn features_no_provider_offers_are_listed_with_a_reason_and_refused() {
    let mut h = Harness::new("new-user");
    let v = h.view();
    let calls = v.unavailable.iter().find(|u| u.capability == "calls").expect("calls listed as unavailable");
    assert!(!calls.reason.is_empty());
    let info = h.session.commands().into_iter().find(|c| c.id == "call.answer").unwrap();
    assert!(!info.enabled && info.reason.is_some());
    let err = h.try_run("call.answer", json!({})).unwrap_err();
    assert!(err.contains("unavailable"));
}

#[test]
fn a_provider_without_send_disables_the_composer_with_a_reason() {
    let mut s = hallway_fixtures::Scenario::load("new-user").unwrap();
    s.capabilities.retain(|c| *c != hallway_provider::Capability::Send);
    let mut h = Harness::with(s);
    let composer = h.view().composer.unwrap();
    assert!(!composer.can_send && composer.reason.is_some());
    assert!(h.try_run("chat.send", json!({"text": "hi"})).is_err());
}
