//! Graph's resources to the engine's model.

use chrono::{DateTime, Utc};
use hallway_model::{ConversationId, Message, MessageId, Person, PersonId, Presence, Reaction};

use crate::body;
use crate::wire;

/// The person a message or reaction came from: a user, or an app posting as itself.
pub fn author(from: &wire::From) -> Option<Person> {
    let (prefix, who) = match (&from.user, &from.application) {
        (Some(u), _) if u.id.is_some() => ("", u),
        (_, Some(a)) if a.id.is_some() => ("app:", a),
        _ => return None,
    };
    let id = format!("{prefix}{}", who.id.as_deref().unwrap_or_default());
    let name = who.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Unknown".into());
    let photo = body::profile_photo(&id);
    Some(Person {
        id: PersonId::new(id),
        display_name: name,
        presence: Presence::Unknown,
        activity: None,
        status_text: None,
        status_expires_at: None,
        photo,
    })
}

/// Reactions Graph names with words, from before reactions were any emoji.
fn emoji_of(reaction_type: &str) -> String {
    match reaction_type {
        "like" => "👍".into(),
        "heart" => "❤️".into(),
        "laugh" => "😆".into(),
        "surprised" => "😮".into(),
        "sad" => "😢".into(),
        "angry" => "😠".into(),
        other => other.to_string(),
    }
}

/// One of the organisation's own emoji as a reaction: its name as `:name:` (letters, digits and a
/// few marks only, at most 40) and its picture, when Microsoft Graph keeps it.
fn custom_reaction(r: &wire::Reaction, by: PersonId) -> Reaction {
    let name: String = r
        .display_name
        .as_deref()
        .unwrap_or_default()
        .trim()
        .chars()
        .map(|c| if c.is_whitespace() { '_' } else { c })
        .filter(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '+'))
        .take(40)
        .collect();
    let name = if name.is_empty() { "custom".to_string() } else { name };
    let image = r.reaction_content_url.as_deref().and_then(body::hosted_content);
    Reaction { emoji: format!(":{name}:"), by: vec![by], custom: true, image }
}

/// A message, and the people named on it. `None` for what is not a person's message (system
/// events) or has no author or time.
pub fn message(conversation: &ConversationId, m: &wire::ChatMessage, root: Option<&str>) -> Option<(Message, Vec<Person>)> {
    if m.message_type.as_deref().is_some_and(|t| t != "message") {
        return None;
    }
    let sent: DateTime<Utc> = m.created_date_time?;
    let author = author(m.from.as_ref()?)?;
    let mut people = vec![author.clone()];
    let deleted = m.deleted_date_time.is_some();
    let mut channel_ids: Vec<u32> = Vec::new();
    let mut mentions = Vec::new();
    let mut channel_mentions = Vec::new();
    for mention in &m.mentions {
        let Some(mentioned) = mention.mentioned.as_ref() else { continue };
        if let Some(u) = mentioned.user.as_ref()
            && let Some(id) = &u.id
        {
            let id = PersonId::new(id.clone());
            if !mentions.contains(&id) {
                mentions.push(id.clone());
            }
            if let Some(name) = u.display_name.clone().filter(|n| !n.trim().is_empty()) {
                let photo = body::profile_photo(id.as_str());
                people.push(Person {
                    id,
                    display_name: name,
                    presence: Presence::Unknown,
                    activity: None,
                    status_text: None,
                    status_expires_at: None,
                    photo,
                });
            }
        } else if let Some(conv) = mentioned.conversation.as_ref() {
            if let Some(at_id) = mention.id {
                channel_ids.push(at_id);
            }
            let text = mention.mention_text.clone().or_else(|| conv.display_name.clone()).filter(|t| !t.trim().is_empty());
            if let Some(text) = text {
                channel_mentions.push(hallway_model::ChannelMention {
                    id: conv.id.clone(),
                    text,
                    kind: conv.conversation_identity_type.clone().or_else(|| Some("channel".into())),
                });
            }
        } else if let Some(tag) = mentioned.tag.as_ref() {
            let text = mention.mention_text.clone().or_else(|| tag.display_name.clone()).filter(|t| !t.trim().is_empty());
            if let Some(text) = text {
                channel_mentions.push(hallway_model::ChannelMention { id: tag.id.clone(), text, kind: Some("tag".into()) });
            }
        }
    }
    let (mut body, mut images) = match (&m.body, deleted) {
        (Some(b), false) => body::read_with_mentions(
            b.content.as_deref().unwrap_or_default(),
            !b.content_type.as_deref().is_some_and(|t| t.eq_ignore_ascii_case("text")),
            &channel_ids,
        ),
        _ => (String::new(), Vec::new()),
    };
    if let Some(subject) = m.subject.as_deref().map(str::trim).filter(|s| !s.is_empty())
        && !deleted
    {
        body = if body.is_empty() { format!("*{subject}*") } else { format!("*{subject}*\n{body}") };
    }
    let mut reactions: Vec<Reaction> = Vec::new();
    for r in &m.reactions {
        let Some(user) = r.user.as_ref().and_then(|u| u.user.as_ref()) else { continue };
        let Some(id) = user.id.clone() else { continue };
        let by = PersonId::new(id);
        let reaction =
            if r.reaction_type == "custom" { custom_reaction(r, by.clone()) } else { Reaction::new(emoji_of(&r.reaction_type), vec![by.clone()]) };
        if reaction.emoji.is_empty() {
            continue;
        }
        match reactions.iter_mut().find(|x| x.emoji == reaction.emoji && x.image == reaction.image) {
            Some(x) if !x.by.contains(&by) => x.by.push(by),
            Some(_) => {}
            None => reactions.push(reaction),
        }
    }
    // Pictures attached as files show as pictures too (their preview), as in the official client.
    if !deleted {
        images.extend(m.attachments.iter().filter_map(crate::cards::picture));
    }
    let message = Message {
        id: MessageId::new(m.id.clone()),
        conversation: conversation.clone(),
        author: author.id,
        sent,
        body,
        reply_to: root.or(m.reply_to_id.as_deref()).filter(|r| *r != m.id).map(MessageId::new),
        quotes: None,
        mentions,
        channel_mentions,
        reactions,
        images,
        attachments: m.attachments.iter().filter_map(crate::cards::attachment).collect(),
        edited: m.last_edited_date_time.is_some() && !deleted,
        deleted,
        web_url: m.web_url.clone().filter(|u| u.starts_with("https://")),
    };
    Some((message, people))
}

pub fn presence(availability: Option<&str>) -> Presence {
    match availability.unwrap_or_default() {
        "Available" => Presence::Available,
        "BeRightBack" => Presence::BeRightBack,
        "AvailableIdle" | "Away" | "BusyIdle" => Presence::Away,
        "Busy" | "InACall" | "InAMeeting" | "InAConferenceCall" => Presence::Busy,
        "DoNotDisturb" | "Presenting" | "Focusing" | "UrgentInterruptionsOnly" => Presence::DoNotDisturb,
        "Offline" => Presence::Offline,
        _ => Presence::Unknown,
    }
}

/// Human-readable activity when Microsoft Graph reports something more specific than the base
/// availability (e.g. `InAMeeting`, `Presenting`, `Focusing`).
pub fn activity(activity: Option<&str>) -> Option<String> {
    let label = match activity? {
        "InAMeeting" => "In a meeting",
        "InACall" | "InAConferenceCall" => "In a call",
        "Presenting" => "Presenting",
        "Focusing" => "Focusing",
        "UrgentInterruptionsOnly" => "Urgent interruptions only",
        "OutOfOffice" => "Out of office",
        _ => return None,
    };
    Some(label.to_string())
}

/// Read a Graph `presenceStatusMessage`: plain text (cleaning HTML when Teams sends it) and
/// UTC expiry time when set. Empty or whitespace-only messages count as cleared (`None`).
pub fn status_message(msg: Option<&wire::PresenceStatusMessage>) -> (Option<String>, Option<DateTime<Utc>>) {
    let Some(msg) = msg else { return (None, None) };
    let text = msg.message.as_ref().and_then(|b| {
        let raw = b.content.as_deref()?;
        let is_html = b.content_type.as_deref().is_some_and(|t| t.eq_ignore_ascii_case("html"));
        let plain = if is_html { body::read(raw, true).0 } else { raw.to_string() };
        let collapsed: String = plain.split_whitespace().collect::<Vec<_>>().join(" ");
        (!collapsed.is_empty()).then_some(collapsed)
    });
    let expires = if text.is_some() { msg.expiry_date_time.as_ref().and_then(parse_utc_date_time) } else { None };
    (text, expires)
}

pub(crate) fn parse_utc_date_time(dt: &wire::DateTimeZone) -> Option<DateTime<Utc>> {
    let raw = dt.date_time.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    // Graph's sentinel for "no expiry" in Teams is year 9999 (e.g. 9999-12-30T23:59:59).
    if raw.starts_with("9999-") {
        return None;
    }
    if let Ok(parsed) = DateTime::parse_from_rfc3339(raw) {
        return Some(parsed.with_timezone(&Utc));
    }
    // Graph returns naive ISO-8601 strings paired with `timeZone: "UTC"`.
    let tz = dt.time_zone.as_deref().unwrap_or("UTC");
    if tz.eq_ignore_ascii_case("UTC") || tz.eq_ignore_ascii_case("Etc/UTC") {
        let naive = chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%dT%H:%M:%S%.f")
            .or_else(|_| chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%dT%H:%M:%S"))
            .ok()?;
        return Some(DateTime::from_naive_utc_and_offset(naive, Utc));
    }
    None
}
