//! The CLI as an agent or CI uses it.

use std::process::Command;

fn cli() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_hallway-cli"));
    c.current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    c
}

#[test]
fn every_journey_meets_its_goal_within_budget() {
    let out = cli().args(["metrics", "--json"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}\n{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn run_prints_the_screen_after_the_steps() {
    let out = cli()
        .args(["run", "--scenario", "new-user", "--cmd", "chat.send={\"text\":\"scripted hello\"}", "--width", "100", "--height", "24"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("scripted hello"));
}

#[test]
fn mcp_refuses_to_start_without_automation_roots() {
    let out = cli().args(["mcp"]).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("automation-read-root"));
}

#[test]
fn provider_check_says_it_is_not_available_yet() {
    let out = cli().args(["provider", "check", "/bin/true"]).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not supported yet"));
}
