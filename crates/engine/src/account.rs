//! Multi-account state, in-app sign-in flow state, and the Settings modal state.
//!
//! No I/O lives here: commands mutate state and push [`AccountAction`] values for the desktop
//! or terminal app shell to run against `hallway-net` (OS keychain + OAuth) and `hallway-settings`.

use serde::{Deserialize, Serialize};

/// Tabs of the Settings modal (`settings.open` / `settings.setTab`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingsTab {
    #[default]
    Account,
    Appearance,
    Notifications,
    Time,
    Privacy,
}

impl SettingsTab {
    pub const ALL: [Self; 5] = [Self::Account, Self::Appearance, Self::Notifications, Self::Time, Self::Privacy];

    pub fn id(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Appearance => "appearance",
            Self::Notifications => "notifications",
            Self::Time => "time",
            Self::Privacy => "privacy",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Account => "Account",
            Self::Appearance => "Appearance",
            Self::Notifications => "Notifications",
            Self::Time => "Time & Dates",
            Self::Privacy => "Privacy & Cache",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.id().eq_ignore_ascii_case(s.trim()))
    }
}

/// The open Settings modal state.
#[derive(Clone, Debug)]
pub struct SettingsModal {
    pub tab: SettingsTab,
    pub return_focus: crate::ui::Focus,
    /// Pending confirmation before signing out of this profile id.
    pub confirm_sign_out: Option<String>,
    /// Pending confirmation before removing this profile id.
    pub confirm_remove: Option<String>,
    /// Whether the inline Entra custom app registration guide is expanded.
    pub show_guide: bool,
    /// Monotonic token incremented when opening Settings in "Add account" mode (from rail `+`).
    pub add_request: u64,
    /// Selected row index for keyboard navigation in the terminal UI.
    pub cursor: usize,
}

/// One account profile mirrored from `config.toml` plus live keychain status.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfileState {
    pub id: String,
    pub label: String,
    /// Custom client id; `None` means Hallway's built-in app registration.
    pub client_id: Option<String>,
    /// Custom tenant id or domain; `None` means `"organizations"`.
    pub tenant: Option<String>,
    /// Whether to request `ChannelMessage.ReadWrite` (admin consent required).
    pub channel_edits: bool,
    /// Signed-in user display name, once known.
    pub user_name: Option<String>,
    /// Whether the OS keychain currently holds tokens for this profile.
    pub signed_in: bool,
    /// Human-readable token expiry or status, if signed in.
    pub token_status: Option<String>,
}

impl Default for AccountProfileState {
    fn default() -> Self {
        Self {
            id: "default".into(),
            label: "Primary account".into(),
            client_id: None,
            tenant: None,
            channel_edits: false,
            user_name: None,
            signed_in: false,
            token_status: None,
        }
    }
}

impl AccountProfileState {
    /// Effective Entra client id (custom or built-in).
    pub fn effective_client_id(&self) -> String {
        self.client_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| hallway_auth::BUILT_IN_CLIENT_ID.map(str::to_string))
            .unwrap_or_default()
    }

    /// Effective Entra tenant (custom or `"organizations"`).
    pub fn effective_tenant(&self) -> String {
        self.tenant.as_deref().map(str::trim).filter(|s| !s.is_empty()).map_or_else(|| hallway_auth::DEFAULT_TENANT.to_string(), str::to_string)
    }

    pub fn is_custom_app(&self) -> bool {
        self.client_id.as_deref().is_some_and(|s| !s.trim().is_empty())
    }
}

/// Current authentication / session mode of the app shell.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AccountMode {
    /// Signed-in live session or standalone `--scenario` fixture run.
    #[default]
    Live,
    /// Not signed in yet: show the Welcome / Sign-In screen.
    SignedOut,
    /// Browser PKCE sign-in is running in the background.
    SigningInBrowser {
        #[serde(rename = "profileId")]
        profile_id: String,
        url: Option<String>,
    },
    /// Device-code sign-in is running in the background.
    SigningInDeviceCode {
        #[serde(rename = "profileId")]
        profile_id: String,
        #[serde(rename = "userCode")]
        user_code: Option<String>,
        #[serde(rename = "verificationUri")]
        verification_uri: Option<String>,
        message: Option<String>,
    },
    /// User chose "Try demo workspace" from the Sign-In screen.
    Demo,
}

/// Side-effecting account/cache actions emitted by engine commands for the app shell to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountAction {
    SignInBrowser {
        profile_id: String,
        channel_edits: bool,
        select_account: bool,
    },
    SignInDeviceCode {
        profile_id: String,
        channel_edits: bool,
    },
    CancelSignIn,
    SignOut {
        profile_id: String,
    },
    SwitchProfile {
        profile_id: String,
    },
    SaveProfile {
        profile_id: String,
        label: String,
        client_id: Option<String>,
        tenant: Option<String>,
        channel_edits: bool,
        sign_in_after: bool,
    },
    AddProfile {
        label: String,
        client_id: Option<String>,
        tenant: Option<String>,
        channel_edits: bool,
        sign_in_after: bool,
    },
    RemoveProfile {
        profile_id: String,
    },
    TryDemo,
    LeaveDemo,
    SetKeepSaved(bool),
    ClearCache,
    /// Configure or disable the self-hosted Graph webhook relay.
    /// `token`: `None` keeps any existing keychain token, `Some(None)` clears it, `Some(Some(t))` saves `t`.
    SetRelay {
        url: Option<String>,
        token: Option<Option<String>>,
    },
}

/// Account & local-cache state owned by [`crate::ui::Ui`].
#[derive(Clone, Debug)]
pub struct AccountState {
    /// True when the app shell manages live sign-in/out (desktop & TUI default launch).
    pub managed: bool,
    pub mode: AccountMode,
    pub active_profile: String,
    pub profiles: Vec<AccountProfileState>,
    /// Last sign-in or configuration error to show on the Sign-In screen or Account tab.
    pub error: Option<String>,
    /// Whether `[saved] keep` is enabled in `config.toml`.
    pub keep_saved: bool,
    /// Display path of the local offline cache folder, if any.
    pub cache_dir: Option<String>,
    /// Configured self-hosted Graph webhook relay base URL, if any.
    pub relay_url: Option<String>,
    /// Whether a relay bearer token is currently saved (never exposes the secret itself).
    pub relay_has_token: bool,
    /// Human-readable live relay status summary.
    pub relay_status: Option<String>,
    /// Whether the session's token refresh expired mid-use (offers one-click "Sign in again").
    pub needs_reauth: bool,
    /// Pending actions for the app shell (`Session::take_account_actions`).
    pub actions: Vec<AccountAction>,
}

impl Default for AccountState {
    fn default() -> Self {
        Self {
            managed: false,
            mode: AccountMode::Live,
            active_profile: "default".into(),
            profiles: vec![AccountProfileState::default()],
            error: None,
            keep_saved: true,
            cache_dir: None,
            relay_url: None,
            relay_has_token: false,
            relay_status: None,
            needs_reauth: false,
            actions: Vec::new(),
        }
    }
}

impl AccountState {
    pub fn active(&self) -> Option<&AccountProfileState> {
        self.profiles.iter().find(|p| p.id == self.active_profile).or_else(|| self.profiles.first())
    }

    pub fn active_mut(&mut self) -> Option<&mut AccountProfileState> {
        let id = self.active_profile.clone();
        if let Some(pos) = self.profiles.iter().position(|p| p.id == id) { self.profiles.get_mut(pos) } else { self.profiles.first_mut() }
    }

    pub fn is_signing_in(&self) -> bool {
        matches!(self.mode, AccountMode::SigningInBrowser { .. } | AccountMode::SigningInDeviceCode { .. })
    }

    pub fn shows_sign_in_screen(&self) -> bool {
        matches!(self.mode, AccountMode::SignedOut | AccountMode::SigningInBrowser { .. } | AccountMode::SigningInDeviceCode { .. })
    }
}

/// View projection of one delegated Microsoft Graph scope for the registration guide.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeView {
    pub name: &'static str,
    pub purpose: &'static str,
    pub admin_consent: bool,
    pub optional: bool,
}

/// Summary of the active account & multi-account profiles included in [`crate::View`].
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub managed: bool,
    pub mode: AccountMode,
    pub active_profile: String,
    pub built_in_client_id: String,
    pub default_tenant: String,
    pub profiles: Vec<AccountProfileState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub needs_reauth: bool,
    pub keep_saved: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_dir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay_url: Option<String>,
    pub relay_has_token: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay_status: Option<String>,
}

/// View projection of the open Settings modal (`settings.open`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub tab: SettingsTab,
    pub tabs: Vec<(&'static str, &'static str)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm_sign_out: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm_remove: Option<String>,
    pub show_guide: bool,
    pub add_request: u64,
    pub cursor: usize,
    pub scopes: Vec<ScopeView>,
    pub redirect_uri: &'static str,
    pub slug_names: bool,
    pub emoticons: bool,
    pub skin_tone: u8,
    pub external_previews: bool,
}

pub fn scope_views() -> Vec<ScopeView> {
    hallway_auth::SCOPE_DETAILS
        .iter()
        .map(|s| ScopeView { name: s.name, purpose: s.purpose, admin_consent: s.admin_consent, optional: s.optional })
        .collect()
}

/// Validate a custom client id string; returns `Ok(None)` for empty (built-in) or `Ok(Some(trimmed))`.
///
/// # Errors
/// When non-empty and not a valid Entra UUID.
pub fn validate_optional_client_id(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if hallway_auth::is_valid_client_id(trimmed) {
        Ok(Some(trimmed.to_string()))
    } else {
        Err("Client ID must be a valid Microsoft Entra UUID (e.g. 00000000-0000-0000-0000-000000000000).".into())
    }
}

/// Validate an optional relay URL; empty disables the relay, non-empty requires `https://`
/// (or loopback `http://localhost` / `http://127.0.0.1` / `http://[::1]` for local dev).
///
/// # Errors
/// When non-empty and not an allowed URL.
pub fn validate_optional_relay_url(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(trimmed) = raw.map(|s| s.trim().trim_end_matches('/')).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if let Some(rest) = trimmed.strip_prefix("https://") {
        let host = rest.split('/').next().unwrap_or("");
        if host.is_empty() || host.contains(char::is_whitespace) {
            return Err("Relay URL must include a valid host.".into());
        }
        return Ok(Some(trimmed.to_string()));
    }
    if let Some(rest) = trimmed.strip_prefix("http://") {
        let authority = rest.split('/').next().unwrap_or("");
        let loopback = authority == "localhost"
            || authority.starts_with("localhost:")
            || authority == "127.0.0.1"
            || authority.starts_with("127.0.0.1:")
            || authority == "[::1]"
            || authority.starts_with("[::1]:");
        if loopback {
            return Ok(Some(trimmed.to_string()));
        }
        return Err("Relay URL must use https:// (http:// is only allowed for localhost/127.0.0.1).".into());
    }
    Err("Relay URL must start with https://.".into())
}
