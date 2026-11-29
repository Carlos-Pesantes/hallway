//! `@mention` completion while typing in a message box, and shortening an accepted mention to its
//! first name on Backspace (keeping the mention bound to the chosen person).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use hallway_model::{Conversation, ConversationId, OutgoingChannelMention, OutgoingMention, Person, PersonId};

use crate::State;
use crate::ui::{DraftChannelMention, DraftMention};

/// How many people are suggested at most while `@name` is typed.
pub(crate) const MAX_SUGGESTIONS: usize = 8;

/// Longest `@query` treated as a live mention search.
const MAX_QUERY_CHARS: usize = 40;

/// An `@query` being typed at the end of `draft`: where its `@` is and the text after it.
/// Ignores `@` inside code/links, mid-word (`a@b`), and any `@` that already belongs to an
/// accepted mention in `existing`.
pub(crate) fn completing<'a>(draft: &'a str, existing: &[DraftMention]) -> Option<(usize, &'a str)> {
    let open = draft.rfind('@')?;
    if existing.iter().any(|m| m.start == open) {
        return None;
    }
    let before = &draft[..open];
    if before.chars().next_back().is_some_and(char::is_alphanumeric) {
        return None;
    }
    if crate::emoji::in_code(before) || crate::emoji::in_link(before) {
        return None;
    }
    let query = &draft[open + 1..];
    if query.starts_with(char::is_whitespace) || query.contains(['\n', '\r', ':']) || query.chars().count() > MAX_QUERY_CHARS {
        return None;
    }
    Some((open, query))
}

/// People suggested for `@query` in the currently open conversation: conversation members and
/// recent speakers first, then other known people (including directory hits), excluding the
/// signed-in person.
pub(crate) fn suggest<'a>(state: &'a State, query: &str) -> Vec<&'a Person> {
    let data = &state.data;
    let conv = state.ui.selected.as_ref().and_then(|id| data.conversation(id));
    let mut members: HashSet<&PersonId> = HashSet::new();
    let mut last_spoke: HashMap<&PersonId, DateTime<Utc>> = HashMap::new();
    if let Some(c) = conv {
        for m in &c.members {
            members.insert(m);
        }
        for msg in data.messages(&c.id) {
            last_spoke.entry(&msg.author).and_modify(|t| *t = (*t).max(msg.sent)).or_insert(msg.sent);
        }
    }
    struct Candidate<'a> {
        tier: u8,
        not_in_conv: bool,
        last_spoke: Option<DateTime<Utc>>,
        lower: String,
        person: &'a Person,
    }
    let q = query.trim().to_lowercase();
    let mut ranked: Vec<Candidate<'a>> = Vec::new();
    for p in data.people.values() {
        if data.is_me(&p.id) {
            continue;
        }
        let in_conv = members.contains(&p.id) || last_spoke.contains_key(&p.id);
        let lower = p.display_name.to_lowercase();
        let tier = if q.is_empty() {
            if in_conv { 0 } else { 1 }
        } else if lower.starts_with(&q) {
            0
        } else if lower.split_whitespace().any(|w| w.starts_with(&q)) {
            1
        } else if lower.contains(&q) {
            2
        } else {
            continue;
        };
        ranked.push(Candidate { tier, not_in_conv: !in_conv, last_spoke: last_spoke.get(&p.id).copied(), lower, person: p });
    }
    // With an empty query (`@` alone), show conversation members/speakers when any are known,
    // falling back to all known people only when the conversation has none yet.
    if q.is_empty() && ranked.iter().any(|c| !c.not_in_conv) {
        ranked.retain(|c| !c.not_in_conv);
    }
    ranked.sort_by(|a, b| {
        a.tier
            .cmp(&b.tier)
            .then(a.not_in_conv.cmp(&b.not_in_conv))
            .then(b.last_spoke.cmp(&a.last_spoke))
            .then_with(|| a.lower.cmp(&b.lower))
            .then_with(|| a.person.id.cmp(&b.person.id))
    });
    ranked.into_iter().take(MAX_SUGGESTIONS).map(|c| c.person).collect()
}

/// Drop any recorded mentions whose span no longer matches `@…` in `draft`.
pub(crate) fn reconcile(draft: &str, mentions: &mut Vec<DraftMention>) {
    mentions.retain(|m| {
        m.len >= 2
            && m.start.checked_add(m.len).is_some_and(|end| end <= draft.len())
            && draft.is_char_boundary(m.start)
            && draft.is_char_boundary(m.start + m.len)
            && draft[m.start..].starts_with('@')
    });
}

/// Handle Backspace at the end of `draft` when it sits right after an accepted mention (with or
/// without its trailing space).
///
/// - `@First Last ` or `@First Last`: drops the last word (`Last`), keeping the mention bound to
///   the same person (and preserving the trailing space when present).
/// - `@First `: drops the trailing space, keeping the mention so punctuation can follow directly.
/// - `@First`: removes the whole mention.
///
/// Returns `true` when Backspace was handled by a mention, `false` for ordinary character delete.
pub(crate) fn backspace(draft: &mut String, mentions: &mut Vec<DraftMention>) -> bool {
    reconcile(draft, mentions);
    let trailing_space = draft.ends_with(' ');
    let end = if trailing_space { draft.len() - 1 } else { draft.len() };
    let Some(idx) = mentions.iter().position(|m| m.start + m.len == end) else {
        return false;
    };
    let m = &mentions[idx];
    let shown = &draft[m.start + 1..end];
    if let Some(cut) = shown.rfind(char::is_whitespace) {
        let shortened = shown[..cut].trim_end();
        if !shortened.is_empty() {
            let new_len = 1 + shortened.len();
            let new_end = m.start + new_len;
            draft.truncate(new_end);
            if trailing_space {
                draft.push(' ');
            }
            mentions[idx].len = new_len;
            return true;
        }
    }
    if trailing_space {
        draft.pop();
        return true;
    }
    let start = m.start;
    draft.truncate(start);
    mentions.remove(idx);
    true
}

/// The shown texts (without leading `@`) of accepted mentions still present in `draft`, for
/// composer highlighting.
pub(crate) fn shown_names(draft: &str, mentions: &[DraftMention]) -> Vec<String> {
    mentions
        .iter()
        .filter_map(|m| {
            let end = m.start.checked_add(m.len)?;
            if end <= draft.len() && draft.is_char_boundary(m.start) && draft.is_char_boundary(end) && draft[m.start..].starts_with('@') {
                let text = &draft[m.start + 1..end];
                (!text.is_empty()).then(|| text.to_string())
            } else {
                None
            }
        })
        .collect()
}

/// Structured outgoing mentions for the accepted mentions still present in `draft`.
pub(crate) fn outgoing(draft: &str, mentions: &[DraftMention]) -> Vec<OutgoingMention> {
    mentions
        .iter()
        .filter_map(|m| {
            let end = m.start.checked_add(m.len)?;
            if end <= draft.len() && draft.is_char_boundary(m.start) && draft.is_char_boundary(end) && draft[m.start..].starts_with('@') {
                let text = &draft[m.start + 1..end];
                (!text.is_empty()).then(|| OutgoingMention { person: m.person.clone(), text: text.to_string() })
            } else {
                None
            }
        })
        .collect()
}

/// A `#channel` offered while `#name` is typed.
#[derive(Clone, Debug)]
pub(crate) struct ChannelChoice {
    pub(crate) conversation: ConversationId,
    pub(crate) name: String,
    pub(crate) detail: Option<String>,
    pub(crate) notify: bool,
}

/// A `#query` being typed at the end of `draft`: where its `#` is and the text after it.
pub(crate) fn completing_channel<'a>(draft: &'a str, existing: &[DraftChannelMention]) -> Option<(usize, &'a str)> {
    let open = draft.rfind('#')?;
    if existing.iter().any(|m| m.start == open) {
        return None;
    }
    let before = &draft[..open];
    if before.chars().next_back().is_some_and(char::is_alphanumeric) {
        return None;
    }
    if crate::emoji::in_code(before) || crate::emoji::in_link(before) {
        return None;
    }
    let query = &draft[open + 1..];
    if query.starts_with(char::is_whitespace) || query.contains(['\n', '\r', ':']) || query.chars().count() > MAX_QUERY_CHARS {
        return None;
    }
    Some((open, query))
}

/// Channels suggested for `#query`: the current channel first (notifying everyone in it), then
/// kept/sidebar channels, then other known channels.
pub(crate) fn suggest_channels(state: &State, query: &str) -> Vec<ChannelChoice> {
    struct Candidate {
        tier: u8,
        not_current: bool,
        not_kept: bool,
        lower: String,
        choice: ChannelChoice,
    }
    let q = query.trim().to_lowercase();
    let current = state.ui.selected.as_ref();
    let mut ranked: Vec<Candidate> = Vec::new();
    for c in state.data.conversations.iter().filter(|c| c.is_channel()) {
        let (_, label, _) = crate::view::conversation_label_for(state, c);
        let (_, raw, _) = crate::view::conversation_label(&state.data, c, false);
        let full = crate::view::full_name(&state.data, c);
        let lower = label.to_lowercase();
        let raw_lower = raw.to_lowercase();
        let full_lower = full.to_lowercase();
        let is_current = current == Some(&c.id);
        let tier = if q.is_empty() || lower.starts_with(&q) || raw_lower.starts_with(&q) {
            0
        } else if lower.split(|ch: char| !ch.is_alphanumeric()).any(|w| w.starts_with(&q))
            || raw_lower.split(|ch: char| !ch.is_alphanumeric()).any(|w| w.starts_with(&q))
        {
            1
        } else if lower.contains(&q) || raw_lower.contains(&q) || full_lower.contains(&q) {
            2
        } else {
            continue;
        };
        let detail = if is_current { Some("notify channel".into()) } else { Some(full) };
        ranked.push(Candidate {
            tier,
            not_current: !is_current,
            not_kept: !crate::view::kept(state, &c.id),
            lower,
            choice: ChannelChoice { conversation: c.id.clone(), name: label, detail, notify: is_current },
        });
    }
    ranked.sort_by(|a, b| {
        a.tier
            .cmp(&b.tier)
            .then(a.not_current.cmp(&b.not_current))
            .then(a.not_kept.cmp(&b.not_kept))
            .then_with(|| a.lower.cmp(&b.lower))
            .then_with(|| a.choice.conversation.cmp(&b.choice.conversation))
    });
    ranked.into_iter().take(MAX_SUGGESTIONS).map(|c| c.choice).collect()
}

/// Drop any recorded `#channel` mentions whose span no longer matches `#…` in `draft`.
pub(crate) fn reconcile_channels(draft: &str, mentions: &mut Vec<DraftChannelMention>) {
    mentions.retain(|m| {
        m.len >= 2
            && m.start.checked_add(m.len).is_some_and(|end| end <= draft.len())
            && draft.is_char_boundary(m.start)
            && draft.is_char_boundary(m.start + m.len)
            && draft[m.start..].starts_with('#')
    });
}

/// Handle Backspace right after an accepted `#channel` mention: drops trailing space first (so
/// punctuation can follow), then deletes the `#channel` token cleanly on the next Backspace.
pub(crate) fn backspace_channel(draft: &mut String, mentions: &mut Vec<DraftChannelMention>) -> bool {
    reconcile_channels(draft, mentions);
    let trailing_space = draft.ends_with(' ');
    let end = if trailing_space { draft.len() - 1 } else { draft.len() };
    let Some(idx) = mentions.iter().position(|m| m.start + m.len == end) else {
        return false;
    };
    if trailing_space {
        draft.pop();
        return true;
    }
    let start = mentions[idx].start;
    draft.truncate(start);
    mentions.remove(idx);
    true
}

/// The shown `#channel` tokens (including leading `#`) still present in `draft`, for highlighting.
pub(crate) fn shown_channel_names(draft: &str, mentions: &[DraftChannelMention]) -> Vec<String> {
    mentions
        .iter()
        .filter_map(|m| {
            let end = m.start.checked_add(m.len)?;
            if end <= draft.len() && draft.is_char_boundary(m.start) && draft.is_char_boundary(end) && draft[m.start..].starts_with('#') {
                let text = &draft[m.start..end];
                (text.len() > 1).then(|| text.to_string())
            } else {
                None
            }
        })
        .collect()
}

/// Resolve outgoing `#channel` mentions from accepted `draft_channel_mentions` plus any manually
/// typed `#<channel-label>` tokens in `draft` matching the current channel or a uniquely named
/// channel.
pub(crate) fn outgoing_channels(state: &State, conv: &ConversationId, draft: &str, explicit: &[DraftChannelMention]) -> Vec<OutgoingChannelMention> {
    let mut out: Vec<OutgoingChannelMention> = Vec::new();
    for m in explicit {
        let Some(end) = m.start.checked_add(m.len) else { continue };
        if end <= draft.len() && draft.is_char_boundary(m.start) && draft.is_char_boundary(end) && draft[m.start..].starts_with('#') {
            let text = &draft[m.start + 1..end];
            if !text.is_empty() && !out.iter().any(|o| o.text == text && o.conversation == m.conversation) {
                let display_name = state.data.conversation(&m.conversation).and_then(|c| c.name.clone());
                out.push(OutgoingChannelMention {
                    conversation: m.conversation.clone(),
                    text: text.to_string(),
                    display_name,
                    notify: &m.conversation == conv,
                });
            }
        }
    }
    // Also recognize `#<channel-label>` typed directly (or edited) without using Tab completion.
    let channels: Vec<(&Conversation, String)> =
        state.data.conversations.iter().filter(|c| c.is_channel()).map(|c| (c, crate::view::conversation_label_for(state, c).1)).collect();
    for (c, label) in &channels {
        if label.is_empty() || out.iter().any(|o| o.text == *label) {
            continue;
        }
        let token = format!("#{label}");
        if !contains_channel_token(draft, &token) {
            continue;
        }
        // Prefer the current channel when names collide; otherwise require a unique label match.
        let matching: Vec<&Conversation> = channels.iter().filter(|(_, l)| l == label).map(|(c, _)| *c).collect();
        let chosen = if matching.iter().any(|m| &m.id == conv) {
            conv
        } else if matching.len() == 1 {
            &c.id
        } else {
            continue;
        };
        if !out.iter().any(|o| o.text == *label && &o.conversation == chosen) {
            let display_name = state.data.conversation(chosen).and_then(|c| c.name.clone());
            out.push(OutgoingChannelMention { conversation: chosen.clone(), text: label.clone(), display_name, notify: chosen == conv });
        }
    }
    out
}

fn contains_channel_token(draft: &str, token: &str) -> bool {
    let mut rest = draft;
    let mut offset = 0;
    while let Some(pos) = rest.find(token) {
        let abs = offset + pos;
        let before_ok = draft[..abs].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after_ok = draft[abs + token.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric() && c != '-');
        if before_ok && after_ok && !crate::emoji::in_code(&draft[..abs]) && !crate::emoji::in_link(&draft[..abs]) {
            return true;
        }
        let step = pos + token.len();
        offset += step;
        rest = &rest[step..];
    }
    false
}
