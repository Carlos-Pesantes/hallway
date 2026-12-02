//! Search queries in the familiar form people type: words and "quoted phrases", with
//! `from:`, `in:`, `before:`, `after:`, `on:` and `has:` modifiers. Providers turn a query into
//! their own search (Graph: KQL) and the engine uses [`SearchQuery::matches`] for messages it
//! already holds, so both read a query the same way.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::{Attachment, Message};

/// What a message must have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Has {
    File,
    Link,
    Image,
    Reaction,
}

/// A parsed query. Words and names are lowercase.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    /// Words and phrases the text must contain.
    pub words: Vec<String>,
    /// Authors, by name (`from:@Ada`, `from:"Ada Lovelace"`); any of them.
    pub from: Vec<String>,
    /// Conversations, by name (`in:#general`, `in:@Ada`); any of them.
    pub within: Vec<String>,
    pub before: Option<NaiveDate>,
    pub after: Option<NaiveDate>,
    pub on: Option<NaiveDate>,
    pub has: Vec<Has>,
    /// Modifiers that didn't parse, so the person can be told.
    pub ignored: Vec<String>,
}

/// Tokens: words, and "quoted phrases" (after `key:` too).
fn tokens(q: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in q.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Parse what was typed. Never fails: anything unknown is a word, or listed in `ignored`.
pub fn parse(q: &str) -> SearchQuery {
    let mut s = SearchQuery::default();
    for t in tokens(q) {
        let Some((key, value)) = t.split_once(':').filter(|(k, v)| !k.is_empty() && !v.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic()))
        else {
            s.words.push(t.to_lowercase());
            continue;
        };
        let value = value.trim();
        let date = || NaiveDate::parse_from_str(value, "%Y-%m-%d").ok();
        match key.to_ascii_lowercase().as_str() {
            "from" => s.from.push(value.trim_start_matches('@').to_lowercase()),
            "in" => s.within.push(value.trim_start_matches(['#', '@']).to_lowercase()),
            "before" if date().is_some() => s.before = date(),
            "after" if date().is_some() => s.after = date(),
            "on" | "during" if date().is_some() => s.on = date(),
            "has" => match value.to_ascii_lowercase().as_str() {
                "file" | "files" | "attachment" => s.has.push(Has::File),
                "link" | "links" => s.has.push(Has::Link),
                "image" | "picture" | "pictures" => s.has.push(Has::Image),
                "reaction" | "reactions" => s.has.push(Has::Reaction),
                _ => s.ignored.push(t.clone()),
            },
            // A word with a colon in it (a time, "re:"): a word.
            "http" | "https" => s.words.push(t.to_lowercase()),
            _ => s.ignored.push(t.clone()),
        }
    }
    s
}

impl SearchQuery {
    /// Nothing to look for.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
            && self.from.is_empty()
            && self.within.is_empty()
            && self.before.is_none()
            && self.after.is_none()
            && self.on.is_none()
            && self.has.is_empty()
    }

    /// Whether `m` matches, given its conversation's name, its author's name, and the calendar
    /// day an instant falls on for the person (their time zone), for the dates.
    pub fn matches(&self, m: &Message, conversation: &str, author: &str, day_of: &dyn Fn(DateTime<Utc>) -> NaiveDate) -> bool {
        if m.deleted || self.is_empty() {
            return false;
        }
        let body = m.body.to_lowercase();
        let names = |list: &[String], target: &str| {
            let target = target.to_lowercase();
            list.is_empty() || list.iter().any(|n| target == *n || target.split_whitespace().any(|w| w == n) || target.starts_with(n.as_str()))
        };
        let day = day_of(m.sent);
        self.words.iter().all(|w| {
            body.contains(w.as_str())
                || m.attachments.iter().any(|a| matches!(a, Attachment::File { name, .. } if name.to_lowercase().contains(w.as_str())))
        }) && names(&self.from, author)
            && names(&self.within, conversation)
            && self.before.is_none_or(|d| day < d)
            && self.after.is_none_or(|d| day > d)
            && self.on.is_none_or(|d| day == d)
            && self.has.iter().all(|h| match h {
                Has::File => m.attachments.iter().any(|a| matches!(a, Attachment::File { .. })),
                Has::Link => body.contains("https://") || body.contains("http://"),
                Has::Image => m.images.iter().any(|i| !i.preview),
                Has::Reaction => !m.reactions.is_empty(),
            })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use super::{Has, parse};
    use crate::{ConversationId, Message, MessageId, PersonId};

    fn msg(body: &str) -> Message {
        Message {
            id: MessageId::new("m"),
            conversation: ConversationId::new("c"),
            author: PersonId::new("p"),
            sent: Utc.with_ymd_and_hms(2026, 11, 20, 23, 30, 0).single().unwrap_or_default(),
            body: body.into(),
            reply_to: None,
            quotes: None,
            mentions: Vec::new(),
            channel_mentions: Vec::new(),
            reactions: Vec::new(),
            images: Vec::new(),
            attachments: Vec::new(),
            edited: false,
            deleted: false,
            web_url: None,
            call_event: None,
        }
    }

    #[test]
    fn modifiers_parse_the_way_they_are_written() {
        let q = parse(r#"kiln "glaze order" from:@Ada in:#general before:2026-12-01 has:file has:nonsense at:5"#);
        assert_eq!(q.words, ["kiln", "glaze order"]);
        assert_eq!(q.from, ["ada"]);
        assert_eq!(q.within, ["general"]);
        assert!(q.before.is_some());
        assert_eq!(q.has, [Has::File]);
        assert_eq!(q.ignored.len(), 2, "{:?}", q.ignored);
        assert!(parse("").is_empty() && parse("   ").is_empty());
    }

    #[test]
    fn matching_needs_every_part_and_dates_follow_the_persons_time_zone() {
        let m = msg("The Glaze order is in");
        let utc = |t: chrono::DateTime<chrono::Utc>| t.date_naive();
        assert!(parse("glaze order").matches(&m, "general", "Ada Lovelace", &utc));
        assert!(parse("from:ada in:#gen").matches(&m, "general", "Ada Lovelace", &utc));
        assert!(!parse("glaze from:bo").matches(&m, "general", "Ada Lovelace", &utc));
        assert!(parse("on:2026-11-20").matches(&m, "c", "a", &utc));
        assert!(
            parse("on:2026-11-21").matches(&m, "c", "a", &|t| (t + chrono::Duration::minutes(60)).date_naive()),
            "23:30 UTC is the next day an hour east"
        );
        assert!(!parse("has:file glaze").matches(&m, "c", "a", &utc));
        let mut doc = msg("plan");
        doc.attachments.push(crate::Attachment::File { name: "plan.pdf".into(), url: "https://contoso.sharepoint.com/plan.pdf".into(), size: None });
        doc.images.push(crate::ImageRef {
            id: crate::ImageId::new("shares/u!abc/driveItem/thumbnails/0/large/content"),
            alt: Some("plan.pdf".into()),
            width: None,
            height: None,
            link: Some("https://contoso.sharepoint.com/plan.pdf".into()),
            preview: true,
        });
        assert!(parse("has:file").matches(&doc, "c", "a", &utc));
        assert!(!parse("has:image").matches(&doc, "c", "a", &utc), "a document preview is not a sent image");
    }
}
