use hallway_engine::Session;
use hallway_fixtures::{FixtureProvider, Scenario};
use hallway_model::FixedClock;
use serde_json::json;

use crate::support::Harness;

#[test]
fn sections_and_stars_made_on_one_device_show_on_another() {
    let mut first = Harness::new("busy-org");
    let section = first.run("sidebar.createSection", json!({"name": "Focus"}))["section"].as_str().unwrap().to_string();
    first.run("sidebar.moveTo", json!({"conversation": "t1c0", "section": section}));
    first.run("sidebar.star", json!({"conversation": "d3"}));
    let kept = first.provider.settings().cloned().expect("the sidebar was saved with the account");

    // Another device: same account, nothing local yet.
    let scenario = Scenario::load("busy-org").unwrap();
    let mut session = Session::new(FixedClock(scenario.now));
    let mut provider = FixtureProvider::new(scenario);
    provider.keep_settings(kept);
    session.settle(&mut provider);
    let v = session.view();
    let focus = v.sidebar.sections.iter().find(|s| s.title == "Focus").expect("the section came across");
    assert!(focus.rows.iter().any(|r| r.conversation.as_str() == "t1c0"));
    assert!(v.sidebar.sections.iter().any(|s| s.id == "starred" && s.rows.iter().any(|r| r.conversation.as_str() == "d3")));
}

#[test]
fn nothing_is_saved_over_settings_that_never_arrived() {
    let mut s = Scenario::load("busy-org").unwrap();
    s.fail_once = vec!["loadSettings".into()];
    let mut h = Harness::with(s);
    h.provider.keep_settings(json!({"version": 1, "sections": [{"id": "s-x", "name": "Kept elsewhere", "members": []}]}));
    h.run("sidebar.star", json!({"conversation": "d3"}));
    let kept = h.provider.settings().unwrap();
    assert_eq!(kept["sections"][0]["name"], "Kept elsewhere", "a failed load must not let defaults overwrite them");
}

#[test]
fn a_broken_settings_file_is_read_for_what_it_holds() {
    let scenario = Scenario::load("new-user").unwrap();
    let mut session = Session::new(FixedClock(scenario.now));
    let mut provider = FixtureProvider::new(scenario);
    provider.keep_settings(json!({"sections": [{"id": 7}, {"id": "ok", "name": "Fine", "members": ["t0c0", 12]}], "starred": "nope"}));
    session.settle(&mut provider);
    assert!(session.view().sidebar.sections.iter().any(|s| s.title == "Fine"));
}
