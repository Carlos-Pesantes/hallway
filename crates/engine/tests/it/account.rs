use hallway_engine::{AccountAction, AccountMode, Focus, SettingsTab};
use serde_json::json;

use crate::support::Harness;

#[test]
fn settings_modal_multi_account_registration_and_sign_in_commands() {
    let mut h = Harness::new("new-user");

    // Open Settings via /settings slash command and switch across tabs.
    h.run("composer.setText", json!({"text": "/settings appearance"}));
    h.run("composer.send", json!({}));
    let v = h.view();
    assert_eq!(v.focus, Focus::Settings);
    assert_eq!(v.settings.as_ref().unwrap().tab, SettingsTab::Appearance);

    h.run("settings.setTab", json!({"tab": "account"}));
    h.run("settings.toggleGuide", json!({}));
    assert!(h.view().settings.as_ref().unwrap().show_guide);
    assert!(!h.view().settings.as_ref().unwrap().scopes.is_empty());

    // Invalid custom Client ID is rejected cleanly.
    let err = h.session.execute("account.saveProfile", &json!({"profile": "default", "label": "Work", "clientId": "not-a-uuid"})).unwrap_err().0;
    assert!(err.contains("UUID"), "expected UUID validation error, got {err}");

    // Valid custom Client ID saves and queues a SaveProfile action.
    let custom_uuid = "11111111-2222-3333-4444-555555555555";
    h.run(
        "account.saveProfile",
        json!({"profile": "default", "label": "Work", "clientId": custom_uuid, "tenant": "contoso.com", "channelEdits": true}),
    );
    let prof = &h.view().account.profiles[0];
    assert_eq!(prof.label, "Work");
    assert_eq!(prof.client_id.as_deref(), Some(custom_uuid));
    assert_eq!(prof.tenant.as_deref(), Some("contoso.com"));
    assert!(prof.channel_edits);

    // Adding a second account profile switches active_profile and allows index-based switching (Ctrl+1/Ctrl+2).
    h.run("account.add", json!({"label": "Consulting", "clientId": "", "tenant": "", "channelEdits": false}));
    assert_eq!(h.view().account.profiles.len(), 2);
    let second_id = h.view().account.active_profile.clone();
    assert_ne!(second_id, "default");

    h.run("account.switch", json!({"index": 0}));
    assert_eq!(h.view().account.active_profile, "default");
    h.run("account.switch", json!({"index": 1}));
    assert_eq!(h.view().account.active_profile, second_id);

    h.run("settings.open", json!({"addAccount": true}));
    assert!(h.view().settings.as_ref().unwrap().add_request > 0);

    // Sign-in browser and cancel transitions update mode and emit AccountActions.
    h.run("account.signIn", json!({"method": "browser", "profile": second_id}));
    assert!(matches!(h.view().account.mode, AccountMode::SigningInBrowser { .. }));
    h.run("account.cancelSignIn", json!({}));
    assert_eq!(h.view().account.mode, AccountMode::SignedOut);

    // Sign-out without confirm asks for confirmation first; with confirm emits SignOut.
    h.run("account.signOut", json!({"profile": "default", "confirm": false}));
    assert_eq!(h.view().settings.as_ref().unwrap().confirm_sign_out.as_deref(), Some("default"));
    h.run("account.signOut", json!({"profile": "default", "confirm": true}));
    assert!(h.view().settings.as_ref().unwrap().confirm_sign_out.is_none());

    // Remove second profile (confirm required, and cannot remove last profile).
    h.run("account.remove", json!({"profile": second_id, "confirm": true}));
    assert_eq!(h.view().account.profiles.len(), 1);
    let last_err = h.session.execute("account.remove", &json!({"profile": "default", "confirm": true})).unwrap_err().0;
    assert!(last_err.contains("at least one"), "{last_err}");

    let actions = h.session.take_account_actions();
    assert!(actions.iter().any(|a| matches!(a, AccountAction::SaveProfile { .. })));
    assert!(actions.iter().any(|a| matches!(a, AccountAction::AddProfile { .. })));
    assert!(actions.iter().any(|a| matches!(a, AccountAction::SignInBrowser { .. })));
    assert!(actions.iter().any(|a| matches!(a, AccountAction::SignOut { .. })));
    assert!(actions.iter().any(|a| matches!(a, AccountAction::RemoveProfile { .. })));

    h.run("settings.close", json!({}));
    assert!(h.view().settings.is_none());
}
