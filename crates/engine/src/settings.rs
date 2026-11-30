//! The app's own settings kept with the account (`loadSettings`/`saveSettings`): custom sidebar
//! sections, starred conversations, collapsed sections, what the person added to the sidebar and
//! the chats they took out of it, so every device shows the same sidebar.

use hallway_model::{ConversationId, MessageId};
use serde_json::{Value, json};

use crate::ui::{CustomSection, Ui};

/// The format's version; a newer one is read for what this version knows.
const VERSION: u32 = 1;
/// Bounds on what is read back (a hostile or broken file can't grow the sidebar without end).
const MAX_SECTIONS: usize = 100;
const MAX_MEMBERS: usize = 2000;

pub(crate) fn to_json(ui: &Ui) -> Value {
    json!({
        "version": VERSION,
        "sections": ui.sections.iter().map(|s| json!({"id": s.id, "name": s.name, "members": s.members})).collect::<Vec<_>>(),
        "starred": ui.starred,
        "collapsed": ui.collapsed,
        "muted": ui.muted,
        "sidebar": ui.sidebar,
        "hidden": ui.hidden.iter().map(|(id, at)| (id.to_string(), json!(at.to_rfc3339()))).collect::<serde_json::Map<String, Value>>(),
        "opened": ui.touched.iter().map(|(id, at)| (id.to_string(), json!(at.to_rfc3339()))).collect::<serde_json::Map<String, Value>>(),
        "threadsFrom": ui.threads_from.map(|at| at.to_rfc3339()),
        "recentEmoji": ui.recent_emoji,
        "emoticons": !ui.emoticons_off,
        "skinTone": ui.skin_tone,
        "statusPresets": ui.status_presets,
        "recentStatuses": ui.recent_statuses,
        "threadsSeen": ui.threads_seen.iter().map(|(id, at)| (id.to_string(), json!(at.to_rfc3339()))).collect::<serde_json::Map<String, Value>>(),
        "channelNames": ui.channel_names.iter().map(|(id, name)| (id.to_string(), json!(name))).collect::<serde_json::Map<String, Value>>(),
    })
}

fn ids(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).take(MAX_MEMBERS).map(str::to_string).collect()
}

/// Take the kept settings; anything malformed is skipped, not fatal.
pub(crate) fn apply(ui: &mut Ui, v: &Value) {
    if let Some(sections) = v.get("sections").and_then(Value::as_array) {
        ui.sections = sections
            .iter()
            .take(MAX_SECTIONS)
            .filter_map(|s| {
                let id = s.get("id")?.as_str()?.to_string();
                let name = s.get("name")?.as_str()?.chars().take(80).collect();
                let members = ids(s.get("members")).into_iter().map(ConversationId::new).collect();
                Some(CustomSection { id, name, members })
            })
            .collect();
    }
    if v.get("starred").is_some() {
        ui.starred = ids(v.get("starred")).into_iter().map(ConversationId::new).collect();
    }
    if v.get("collapsed").is_some() {
        ui.collapsed = ids(v.get("collapsed")).into_iter().collect();
    }
    if v.get("muted").is_some() {
        ui.muted = ids(v.get("muted")).into_iter().map(ConversationId::new).collect();
    }
    if v.get("sidebar").is_some() {
        ui.sidebar = ids(v.get("sidebar")).into_iter().map(ConversationId::new).collect();
    }
    if let Some(hidden) = v.get("hidden").and_then(Value::as_object) {
        ui.hidden = times(hidden);
    }
    if let Some(opened) = v.get("opened").and_then(Value::as_object) {
        ui.touched = times(opened);
    }
    if v.get("recentEmoji").is_some() {
        // Emoji only: a short string each, as many as are remembered.
        ui.recent_emoji = ids(v.get("recentEmoji")).into_iter().filter(|e| !e.is_empty() && e.chars().count() <= 12).take(16).collect();
    }
    if let Some(tone) = v.get("skinTone").and_then(Value::as_u64).and_then(|t| u8::try_from(t).ok()).filter(|t| *t <= crate::emoji::TONE_COUNT) {
        ui.skin_tone = tone;
    }
    if let Some(on) = v.get("emoticons").and_then(Value::as_bool) {
        ui.emoticons_off = !on;
    }
    if let Some(presets) = v.get("statusPresets").and_then(Value::as_array) {
        ui.status_presets = presets
            .iter()
            .take(crate::status::MAX_CUSTOM_PRESETS)
            .filter_map(|p| serde_json::from_value::<crate::status::StatusPreset>(p.clone()).ok())
            .map(|mut p| {
                p.custom = true;
                p.emoji = p.emoji.chars().take(12).collect();
                p.text = p.text.chars().take(crate::status::MAX_STATUS_CHARS).collect();
                p
            })
            .filter(|p| !p.emoji.is_empty() || !p.text.is_empty())
            .collect();
    }
    if let Some(recent) = v.get("recentStatuses").and_then(Value::as_array) {
        ui.recent_statuses = recent
            .iter()
            .take(crate::status::MAX_RECENT_STATUSES)
            .filter_map(|p| serde_json::from_value::<crate::status::StatusPreset>(p.clone()).ok())
            .map(|mut p| {
                p.custom = false;
                p.emoji = p.emoji.chars().take(12).collect();
                p.text = p.text.chars().take(crate::status::MAX_STATUS_CHARS).collect();
                p
            })
            .filter(|p| !p.emoji.is_empty() || !p.text.is_empty())
            .collect();
    }
    if let Some(at) = v.get("threadsFrom").and_then(Value::as_str).and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()) {
        ui.threads_from = Some(at.with_timezone(&chrono::Utc));
    }
    if let Some(seen) = v.get("threadsSeen").and_then(Value::as_object) {
        // Merged: a thread looked at here before the kept settings came stays seen.
        for (id, at) in times(seen) {
            let at = ui.threads_seen.get(&MessageId::new(id.to_string())).copied().map_or(at, |mine| mine.max(at));
            ui.threads_seen.insert(MessageId::new(id.to_string()), at);
        }
    }
    if let Some(names) = v.get("channelNames").and_then(Value::as_object) {
        ui.channel_names = names
            .iter()
            .take(MAX_MEMBERS)
            .filter_map(|(id, val)| {
                let cleaned = clean_channel_name(val.as_str()?);
                (!cleaned.is_empty()).then(|| (ConversationId::new(id.clone()), cleaned))
            })
            .collect();
    }
}

/// Normalize a user-provided local channel name: strip leading `#`, trim, cap at 80 chars.
pub(crate) fn clean_channel_name(raw: &str) -> String {
    raw.trim().trim_start_matches('#').trim().chars().take(80).collect()
}

/// Conversation ids with a time each; malformed ones are skipped.
fn times(m: &serde_json::Map<String, Value>) -> std::collections::BTreeMap<ConversationId, chrono::DateTime<chrono::Utc>> {
    m.iter()
        .take(MAX_MEMBERS)
        .filter_map(|(id, at)| {
            let at = chrono::DateTime::parse_from_rfc3339(at.as_str()?).ok()?.with_timezone(&chrono::Utc);
            Some((ConversationId::new(id.clone()), at))
        })
        .collect()
}
