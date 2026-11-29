//! The settings file round trip: what the person changes over the control channel is what the
//! next start reads.

use craft_settings::Location;
use hallway_automation::{Host, dispatch, keys};
use hallway_settings::Settings;
use serde_json::json;

fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("st-settings-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_shortcut_set_in_one_run_is_there_in_the_next() {
    let dir = folder("roundtrip");
    let (mut settings, problems) = Settings::open_in(Location::Dir(dir.clone()));
    assert!(problems.is_empty(), "{problems:?}");
    let mut host = Host::fixture("new-user").unwrap();
    settings.apply(&mut host);
    dispatch(&mut host, "keys.set", &json!({"command": "nav.quickSwitch", "keys": ["Ctrl+P"]})).unwrap();
    settings.tick(&mut host);
    settings.flush().unwrap();

    let (settings, _) = Settings::open_in(Location::Dir(dir.clone()));
    let mut next = Host::fixture("new-user").unwrap();
    settings.apply(&mut next);
    assert_eq!(keys::keys_for(&next.keymap, "nav.quickSwitch"), vec!["Ctrl+P".to_string()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn time_choices_made_by_command_are_kept_and_a_bad_zone_falls_back() {
    let dir = folder("time");
    let (mut settings, _) = Settings::open_in(Location::Dir(dir.clone()));
    let mut host = Host::fixture("new-user").unwrap();
    settings.apply(&mut host);
    host.execute("time.set", &json!({"zone": "Asia/Kolkata", "hours": "12h"})).unwrap();
    settings.tick(&mut host);
    let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
    assert!(text.contains("Asia/Kolkata") && text.contains("12h"), "{text}");

    let (settings, _) = Settings::open_in(Location::Dir(dir.clone()));
    let mut next = Host::fixture("new-user").unwrap();
    settings.apply(&mut next);
    assert_eq!(next.session.view().time.zone, "Asia/Kolkata");

    std::fs::write(dir.join("config.toml"), "schema_version = 1\n[time]\nzone = \"Mars/Olympus\"\n").unwrap();
    let (settings, _) = Settings::open_in(Location::Dir(dir.clone()));
    let mut odd = Host::fixture("new-user").unwrap();
    settings.apply(&mut odd);
    let view = odd.session.view();
    assert_ne!(view.time.zone, "Mars/Olympus");
    assert!(view.notice.is_some_and(|n| n.contains("Mars/Olympus")), "the person is told");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_saved_copy_reopens_the_account_and_signing_out_deletes_it() {
    let dir = folder("copy");
    let (mut settings, _) = Settings::open_in(Location::Dir(dir.join("config")));
    settings.keep_saved_in(Some(dir.join("cache")));
    let mut host = Host::fixture("busy-org").unwrap();
    host.execute("nav.select", &json!({"conversation": "t1c0"})).unwrap();
    settings.save_copy(&mut host, true);
    let file =
        std::fs::read_dir(dir.join("cache")).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("account-")).unwrap().path();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o077, 0, "only you can read it");
    }

    let scenario = hallway_fixtures::Scenario::load("busy-org").unwrap();
    let session = hallway_engine::Session::new(hallway_model::FixedClock(scenario.now));
    let mut next = Host::new(session, Box::new(hallway_fixtures::FixtureProvider::new(scenario)), "busy-org");
    assert!(settings.restore_saved(&mut next));
    assert!(next.session.view().saved.is_some());

    assert_eq!(hallway_settings::saved::forget(&dir.join("cache")).unwrap(), 1);
    let mut after = Host::new(
        hallway_engine::Session::new(hallway_model::FixedClock(chrono::Utc::now())),
        Box::new(hallway_fixtures::FixtureProvider::new(hallway_fixtures::Scenario::load("busy-org").unwrap())),
        "busy-org",
    );
    assert!(!settings.restore_saved(&mut after), "nothing left after signing out");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pictures_in_kept_messages_show_at_once_next_time_and_go_with_the_copy() {
    let dir = folder("pictures");
    let (mut settings, _) = Settings::open_in(Location::Dir(dir.join("config")));
    settings.keep_saved_in(Some(dir.join("cache")));
    let scenario = hallway_fixtures::Scenario::load("busy-org").unwrap();
    let with = scenario.messages.iter().find(|m| !m.images.is_empty()).unwrap().clone();
    let mut host = Host::fixture("busy-org").unwrap();
    host.execute("nav.select", &json!({"conversation": with.conversation})).unwrap();
    host.settle();
    assert!(host.session.image(with.images[0].id.as_str()).is_some(), "it came");
    settings.save_copy(&mut host, true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.join("cache").join("pictures")).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "only you can read them");
    }

    // The next start, before the provider has answered anything.
    let session = hallway_engine::Session::new(hallway_model::FixedClock(scenario.now));
    let mut next = Host::new(session, Box::new(hallway_fixtures::FixtureProvider::new(scenario)), "busy-org");
    assert!(settings.restore_saved(&mut next));
    assert!(next.session.image(with.images[0].id.as_str()).is_some(), "the picture shows from what was kept");

    hallway_settings::saved::forget(&dir.join("cache")).unwrap();
    assert!(!dir.join("cache").join("pictures").exists(), "signing out takes them too");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_file_is_kept_aside_and_the_app_still_starts() {
    let dir = folder("damaged");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config.toml"), "shortcuts = [[[ not toml").unwrap();
    let (settings, problems) = Settings::open_in(Location::Dir(dir.clone()));
    assert!(problems.iter().any(|p| p.contains("damaged")), "the person is told: {problems:?}");
    let mut host = Host::fixture("new-user").unwrap();
    settings.apply(&mut host);
    assert_eq!(keys::keys_for(&host.keymap, "nav.quickSwitch"), vec!["Ctrl+K".to_string()], "defaults");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn channel_slug_names_defaults_on_and_roundtrips_through_config_toml() {
    let dir = folder("channel-slugs");
    let (mut settings, _) = Settings::open_in(Location::Dir(dir.clone()));
    let mut host = Host::fixture("busy-org").unwrap();
    settings.apply(&mut host);
    assert!(host.session.channel_slugs(), "enabled by default");

    host.execute("channels.slugNames", &json!({"on": false})).unwrap();
    settings.tick(&mut host);
    let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
    assert!(text.contains("[channels]") && text.contains("slug_names = false"), "{text}");

    let (settings, _) = Settings::open_in(Location::Dir(dir.clone()));
    let mut next = Host::fixture("busy-org").unwrap();
    settings.apply(&mut next);
    assert!(!next.session.channel_slugs(), "opt-out persists to the next run");
    let _ = std::fs::remove_dir_all(&dir);
}
