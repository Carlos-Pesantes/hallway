use serde_json::json;

use crate::support::Harness;

#[test]
fn a_theme_is_chosen_by_id_and_an_unknown_one_changes_nothing() {
    let mut h = Harness::new("new-user");
    let themes = h.view().appearance.themes;
    assert!(themes.iter().any(|t| t.dark) && themes.iter().any(|t| !t.dark), "light and dark themes to choose from");
    h.run("appearance.set", json!({"theme": "solarized-dark"}));
    assert_eq!(h.view().appearance.theme.as_deref(), Some("solarized-dark"));
    assert!(h.try_run("appearance.set", json!({"theme": "neon-pink"})).is_err());
    assert_eq!(h.view().appearance.theme.as_deref(), Some("solarized-dark"), "a refused id leaves the choice");
    h.run("appearance.set", json!({"theme": "auto"}));
    assert!(h.view().appearance.theme.is_none());
}
