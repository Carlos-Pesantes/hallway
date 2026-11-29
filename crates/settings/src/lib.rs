//! What the apps keep on this computer: the settings file, and the saved copy of the account
//! ([`saved`]).
//!
//! The settings file is `config.toml` in the platform's config folder (`~/.config/hallway/`
//! on Linux), read and written by craft-settings, which never fails to load, saves atomically a
//! moment after a change, keeps a backup and moves a damaged file aside.
//!
//! `HALLWAY_CONFIG_DIR` picks another folder; set to nothing, nothing is read or written
//! (tests and agents). The headless host behind the CLI and MCP never reads it.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod saved;

use craft_keymap::Overrides;
use craft_settings::{Location, SettingsStore};
use hallway_automation::Host;
use hallway_engine::time::{Local, TimeChoices, Zone};
use serde::{Deserialize, Serialize};

/// `[saved]`: whether to keep a copy of the account on this computer.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct SavedPrefs {
    pub keep: bool,
}

impl Default for SavedPrefs {
    fn default() -> Self {
        Self { keep: true }
    }
}

/// `[previews]`: whether non-Microsoft `https://` links fetch OpenGraph previews directly.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct PreviewPrefs {
    pub external: bool,
}

impl Default for PreviewPrefs {
    fn default() -> Self {
        Self { external: true }
    }
}

/// `[channels]`: whether channel names are normalized to lowercase `#channel-slug` form.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct ChannelPrefs {
    pub slug_names: bool,
}

impl Default for ChannelPrefs {
    fn default() -> Self {
        Self { slug_names: true }
    }
}

/// What the file holds.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Prefs {
    /// Keys changed from their defaults, as `[[shortcuts]]` tables of `command` and `keys`
    /// (`keys.set` writes them; `keys.list` shows the result).
    #[serde(with = "craft_keymap::keymap::overrides_list")]
    pub shortcuts: Overrides,
    /// How times read (`[time]`: `zone`, `hours` = "24h" | "12h", `dates` = "month-day" |
    /// "day-month"); a key left out follows the system.
    pub time: TimeChoices,
    pub saved: SavedPrefs,
    pub appearance: AppearancePrefs,
    pub notifications: NotificationPrefs,
    pub previews: PreviewPrefs,
    pub channels: ChannelPrefs,
}

/// `[notifications]`: what notifies (`notifications.set`), and in the terminal app how
/// (`via` = "auto" | "terminal" | "desktop" | "bell").
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct NotificationPrefs {
    pub enabled: bool,
    pub direct: bool,
    pub mentions: bool,
    pub preview: bool,
    pub sound: bool,
    pub via: Option<String>,
}

impl Default for NotificationPrefs {
    fn default() -> Self {
        Self::from_engine(&hallway_engine::NotifyPrefs::default(), None)
    }
}

impl NotificationPrefs {
    fn from_engine(p: &hallway_engine::NotifyPrefs, via: Option<String>) -> Self {
        Self { enabled: p.enabled, direct: p.direct, mentions: p.mentions, preview: p.preview, sound: p.sound, via }
    }

    fn engine(&self) -> hallway_engine::NotifyPrefs {
        hallway_engine::NotifyPrefs { enabled: self.enabled, direct: self.direct, mentions: self.mentions, preview: self.preview, sound: self.sound }
    }
}

/// `[appearance]`: `theme` is a theme id (`View.appearance.themes`); left out, ours, light or
/// dark as the system is.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct AppearancePrefs {
    pub theme: Option<String>,
}

impl craft_settings::Settings for Prefs {
    const APP_ID: &'static str = "hallway";
    const SCHEMA_VERSION: u32 = 1;
}

/// The open settings file, and where the saved copy goes.
pub struct Settings {
    store: SettingsStore<Prefs>,
    /// The saved copy's folder; `None` when none is kept.
    saved_in: Option<std::path::PathBuf>,
    /// The revision and time of the last saved copy.
    last_copy: (u64, Option<chrono::DateTime<chrono::Utc>>),
}

impl Settings {
    /// Open the file where craft-settings finds it. The second value lists what to tell the
    /// person: a damaged file moved aside, sections reset to defaults, a folder that can't be
    /// written.
    pub fn open() -> (Self, Vec<String>) {
        Self::open_in(Location::Auto)
    }

    /// Open the file in `location` (`Location::Dir` for a test folder).
    pub fn open_in(location: Location) -> (Self, Vec<String>) {
        let (store, report) = SettingsStore::<Prefs>::open(location);
        let mut problems = Vec::new();
        if let Some(moved) = &report.broken_moved_to {
            problems.push(format!("The settings file was damaged; it was kept as {} and defaults are used.", moved.display()));
        }
        for e in &report.section_errors {
            problems.push(format!("Settings: {e:?}; that section uses its defaults."));
        }
        if let Some(why) = &report.read_only {
            problems.push(format!("Settings can't be saved: {why:?}."));
        }
        let saved_in = if store.get().saved.keep { saved::folder() } else { None };
        (Self { store, saved_in, last_copy: (0, None) }, problems)
    }

    pub fn prefs(&self) -> &Prefs {
        self.store.get()
    }

    /// Where the file is, when there is one.
    pub fn path(&self) -> Option<&std::path::Path> {
        self.store.path()
    }

    /// Give `host` these settings: how the system reads times, the person's time choices and
    /// shortcuts. Entries that can't be used are said on the notice line and kept in the file.
    pub fn apply(&self, host: &mut Host) {
        host.session.set_system_time(system_time());
        host.session.set_time_choices(self.prefs().time.clone());
        host.session.set_appearance(hallway_engine::appearance::Appearance { theme: self.prefs().appearance.theme.clone() });
        host.session.set_notify_prefs(self.prefs().notifications.engine());
        host.session.set_external_previews(self.prefs().previews.external);
        host.session.set_channel_slugs(self.prefs().channels.slug_names);
        host.keymap.set_overrides(self.prefs().shortcuts.clone());
        let problems = host.keymap.problems();
        if !problems.is_empty() {
            let text = format!("{} shortcut setting(s) couldn't be used; keys.list shows them.", problems.len());
            let _ = host.execute("notice.show", &serde_json::json!({"text": text}));
        }
    }

    /// Take what changed in `host` (shortcuts or time settings, from a command, the control
    /// channel or MCP) and save it.
    /// Call every frame or tick; it writes only after a change, which is rare, so it writes at
    /// once. A failed save is said on the notice line.
    pub fn tick(&mut self, host: &mut Host) {
        let time = host.session.time_choices();
        let theme = &host.session.appearance().theme;
        let notify = host.session.notify_prefs();
        let external_previews = host.session.external_previews();
        let slug_names = host.session.channel_slugs();
        if !host.keys_changed
            && *time == self.prefs().time
            && *theme == self.prefs().appearance.theme
            && *notify == self.prefs().notifications.engine()
            && external_previews == self.prefs().previews.external
            && slug_names == self.prefs().channels.slug_names
        {
            return;
        }
        host.keys_changed = false;
        let (shortcuts, time, theme) = (host.keymap.overrides().clone(), time.clone(), theme.clone());
        let notifications = NotificationPrefs::from_engine(notify, self.prefs().notifications.via.clone());
        if self.store.update(|p| {
            p.shortcuts = shortcuts;
            p.time = time;
            p.appearance.theme = theme;
            p.notifications = notifications;
            p.previews.external = external_previews;
            p.channels.slug_names = slug_names;
        }) && let Err(e) = self.store.flush()
        {
            let _ = host.execute("notice.show", &serde_json::json!({"text": format!("Settings weren't saved: {e}")}));
        }
    }

    /// Keep the saved copies in `dir` (tests), or none.
    pub fn keep_saved_in(&mut self, dir: Option<std::path::PathBuf>) {
        self.saved_in = dir;
    }

    /// Show the saved copy of `host`'s account until its provider answers. `true` when there
    /// was one to show.
    pub fn restore_saved(&self, host: &mut Host) -> bool {
        let Some(dir) = &self.saved_in else { return false };
        let provider = host.provider.info().id;
        let Some(copy) = saved::load(dir, &provider) else { return false };
        let pictures = copy.pictures.clone();
        if !host.session.restore(copy) {
            return false;
        }
        // The pictures of the kept messages show at once too.
        host.session.restore_pictures(saved::load_pictures(dir, &pictures));
        true
    }

    /// Save a copy of the account when it changed and the last copy is a minute old, or now with
    /// `force` (on quit). A failed save is said on the notice line.
    pub fn save_copy(&mut self, host: &mut Host, force: bool) {
        let Some(dir) = self.saved_in.clone() else { return };
        let now = chrono::Utc::now();
        let revision = host.session.revision();
        let due = self.last_copy.1.is_none_or(|t| now - t >= chrono::Duration::minutes(1));
        if revision == self.last_copy.0 || (!force && !due) {
            return;
        }
        self.last_copy = (revision, Some(now));
        if let Err(e) = saved::save(&dir, host) {
            let _ = host.execute("notice.show", &serde_json::json!({"text": format!("The copy kept for offline wasn't saved: {e}")}));
        }
    }

    /// Save now (on quit).
    ///
    /// # Errors
    /// When the file can't be written.
    pub fn flush(&mut self) -> Result<(), String> {
        self.store.flush().map_err(|e| e.to_string())
    }
}

/// How this computer reads times: its IANA zone (or its offset now, when it names none), and the
/// clock and date order of its locale (`LC_ALL`, `LC_TIME`, `LANG`).
pub fn system_time() -> Local {
    let zone = iana_time_zone::get_timezone()
        .ok()
        .and_then(|name| Zone::parse(&name))
        .unwrap_or_else(|| Zone::from_offset_minutes(chrono::Local::now().offset().local_minus_utc() / 60));
    let locale = ["LC_ALL", "LC_TIME", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default();
    Local::for_locale(&locale, zone)
}
