//! Built-in personas: synthetic accounts that exercise the layout and behaviour at different
//! densities. All names and text are invented here.

use chrono::{DateTime, Duration, TimeZone, Utc};
use hallway_model::{
    Attachment, CardAction, Conversation, ConversationId, ConversationKind, ImageId, ImageRef, Message, MessageId, Person, PersonId, Presence,
    Reaction, Team, TeamId,
};

use crate::rng::Rng;
use crate::{Scenario, default_capabilities};

/// Every built-in persona, by the name `Scenario::load` and `--scenario` take.
pub const NAMES: [&str; 5] = ["busy-org", "new-user", "rtl-long-names", "flaky-network", "big-org"];

/// A built-in persona.
pub fn by_name(name: &str) -> Option<Scenario> {
    match name {
        "busy-org" => Some(busy_org()),
        "new-user" => Some(new_user()),
        "rtl-long-names" => Some(rtl_long_names()),
        "flaky-network" => Some(flaky_network()),
        "big-org" => Some(big_org()),
        _ => None,
    }
}

/// Tuesday 2026-11-24 15:30 UTC: every persona's "now".
fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 24, 15, 30, 0).single().unwrap_or_default()
}

const FIRST: [&str; 24] = [
    "Ada", "Bram", "Cleo", "Dario", "Elin", "Femi", "Greta", "Hugo", "Ines", "Jonah", "Kaia", "Luca", "Mira", "Nils", "Oona", "Pavel", "Quinn",
    "Rosa", "Sami", "Tove", "Uma", "Viggo", "Wren", "Yusuf",
];
const LAST: [&str; 16] = [
    "Ashgrove",
    "Brightwater",
    "Coldbrook",
    "Dunmore",
    "Elderfield",
    "Fairholm",
    "Greystone",
    "Hollowell",
    "Ironwood",
    "Juniper",
    "Kestrel",
    "Larkspur",
    "Millbrook",
    "Northcote",
    "Oakhurst",
    "Pebblestone",
];
const TEAMS: [&str; 12] =
    ["Platform", "Design", "Mobile", "Data", "Sales", "Support", "Marketing", "Finance", "People", "Security", "Research", "Operations"];
const CHANNELS: [&str; 10] = ["general", "standup", "incidents", "releases", "random", "planning", "reviews", "help", "announcements", "social"];
const OPENERS: [&str; 12] = [
    "Quick question about",
    "Heads up on",
    "Notes from today's sync on",
    "Can someone take a look at",
    "Update:",
    "Reminder about",
    "Proposal for",
    "Thanks everyone for",
    "Blocked on",
    "Shipped",
    "Draft ready for",
    "Looking for feedback on",
];
const TOPICS: [&str; 12] = [
    "the onboarding flow",
    "next week's release",
    "the quarterly plan",
    "the flaky build",
    "the new dashboard",
    "customer escalations",
    "the hiring loop",
    "the budget review",
    "the search latency spike",
    "the offsite agenda",
    "the API migration",
    "the support rota",
];
const REPLIES: [&str; 10] = [
    "Looking now.",
    "+1, sounds good to me.",
    "I can pick this up tomorrow.",
    "Do we have numbers for that?",
    "Done, see the updated doc.",
    "Let's discuss in the sync.",
    "Thanks! That fixed it.",
    "Not sure, let me check with the team.",
    "Agreed. Shipping it.",
    "Can we push this to Thursday?",
];
const EMOJI: [&str; 6] = ["👍", "🎉", "👀", "✅", "😂", "🙏"];

/// Builds a scenario one piece at a time.
struct Builder {
    s: Scenario,
    next_msg: u64,
}

impl Builder {
    fn new(name: &str, description: &str, provenance: &str) -> Self {
        Self {
            s: Scenario {
                name: name.into(),
                description: description.into(),
                provenance: provenance.into(),
                now: now(),
                me: PersonId::new("me"),
                people: Vec::new(),
                teams: Vec::new(),
                conversations: Vec::new(),
                messages: Vec::new(),
                capabilities: default_capabilities(),
                fail_once: Vec::new(),
                settings: None,
            },
            next_msg: 1,
        }
    }

    fn person(&mut self, id: &str, name: &str, presence: Presence) -> PersonId {
        let id = PersonId::new(id);
        let handle: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '.' })
            .collect::<String>()
            .trim_matches('.')
            .to_string();
        self.s.people.push(Person {
            id: id.clone(),
            display_name: name.into(),
            presence,
            activity: None,
            status_text: None,
            status_expires_at: None,
            photo: None,
            email: (!handle.is_empty()).then(|| format!("{handle}@example.test")),
        });
        id
    }

    fn team(&mut self, id: &str, name: &str) -> TeamId {
        let id = TeamId::new(id);
        self.s.teams.push(Team { id: id.clone(), name: name.into() });
        id
    }

    fn conversation(&mut self, id: &str, kind: ConversationKind, name: Option<&str>, members: Vec<PersonId>) -> ConversationId {
        let id = ConversationId::new(id);
        self.s.conversations.push(Conversation {
            id: id.clone(),
            kind,
            name: name.map(str::to_string),
            members,
            last_read: None,
            muted: false,
            last_activity: None,
            last_read_at: None,
            meeting_url: None,
            meeting_at: None,
            primary: false,
            meeting: false,
            last_message: None,
        });
        id
    }

    fn message(&mut self, conv: &ConversationId, author: &PersonId, minutes_ago: i64, body: &str, reply_to: Option<&MessageId>) -> MessageId {
        let id = MessageId::new(format!("m{}", self.next_msg));
        self.next_msg += 1;
        self.s.messages.push(Message {
            id: id.clone(),
            conversation: conv.clone(),
            author: author.clone(),
            sent: self.s.now - Duration::minutes(minutes_ago),
            body: body.into(),
            reply_to: reply_to.cloned(),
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
        });
        id
    }

    fn last_message_mut(&mut self) -> Option<&mut Message> {
        self.s.messages.last_mut()
    }

    /// Mark `conv` read up to its newest message older than `minutes_ago`.
    fn read_until(&mut self, conv: &ConversationId, minutes_ago: i64) {
        let cutoff = self.s.now - Duration::minutes(minutes_ago);
        let last = self.s.messages.iter().filter(|m| &m.conversation == conv && m.sent <= cutoff).max_by_key(|m| m.sent).map(|m| m.id.clone());
        if let Some(c) = self.s.conversations.iter_mut().find(|c| &c.id == conv) {
            c.last_read = last;
        }
    }

    /// Keep these conversations in the sidebar, as an earlier session left it.
    fn kept_in_sidebar(&mut self, ids: &[ConversationId]) {
        self.s.settings = Some(serde_json::json!({"version": 1, "sidebar": ids}));
    }

    fn done(mut self) -> Scenario {
        // Each team's general channel is its main one, as every team has.
        for c in &mut self.s.conversations {
            c.primary = c.is_channel() && c.name.as_deref() == Some("general");
        }
        self.s
    }
}

/// A large, active organisation: 12 teams with 10 channels each, 40 direct and group chats,
/// threads, mentions, reactions and unread messages everywhere. Exercises density.
pub fn busy_org() -> Scenario {
    let mut b = Builder::new(
        "busy-org",
        "A large, active organisation: 120 channels, 40 chats, threads, mentions and unread messages.",
        "Generated by hallway_fixtures::personas::busy_org (seed 7). Synthetic: invented names and text.",
    );
    let mut rng = Rng::new(7);
    let me = b.person("me", "Sam Rivera", Presence::Available);
    let mut people = Vec::new();
    for i in 0..40 {
        let name = format!("{} {}", FIRST[i % FIRST.len()], LAST[(i * 7 + i / FIRST.len()) % LAST.len()]);
        let presence = [Presence::Available, Presence::Away, Presence::Busy, Presence::Offline, Presence::DoNotDisturb][i % 5];
        let id = b.person(&format!("p{i}"), &name, presence);
        people.push(id);
    }
    if let Some(p) = b.s.people.get_mut(3) {
        p.status_text = Some("🌴 Out until Monday".into());
    }
    // Two people in three have a profile photo; the rest show their initials.
    for (i, p) in b.s.people.iter_mut().enumerate() {
        if i % 3 != 2 {
            p.photo = Some(ImageId::new(format!("fixture-avatar/{}", p.id)));
        }
    }
    for (t, team_name) in TEAMS.iter().enumerate() {
        let team = b.team(&format!("t{t}"), team_name);
        for (c, ch) in CHANNELS.iter().enumerate() {
            let mut members = vec![me.clone()];
            members.extend(people.iter().skip((t * 3 + c) % 20).take(12).cloned());
            let conv = b.conversation(&format!("t{t}c{c}"), ConversationKind::Channel { team: team.clone() }, Some(ch), members.clone());
            let posts = 3 + rng.below(6);
            for p in 0..posts {
                let author = rng.pick(&members).cloned().unwrap_or_else(|| me.clone());
                let minutes = i64::try_from((posts - p) * 170 + rng.below(160)).unwrap_or(0);
                let body = format!("{} {}", rng.pick(&OPENERS).unwrap_or(&""), rng.pick(&TOPICS).unwrap_or(&""));
                let root = b.message(&conv, &author, minutes, &body, None);
                if rng.chance(12)
                    && let Some(m) = b.last_message_mut()
                {
                    m.body = format!("@Sam Rivera {}", m.body);
                    m.mentions.push(me.clone());
                }
                if rng.chance(35)
                    && let Some(m) = b.last_message_mut()
                {
                    let emoji = EMOJI[rng.below(EMOJI.len())].to_string();
                    let by = members.iter().take(1 + rng.below(5)).cloned().collect();
                    m.reactions.push(Reaction::new(emoji, by));
                }
                if rng.chance(30) {
                    let replies = 1 + rng.below(8);
                    for r in 0..replies {
                        let author = rng.pick(&members).cloned().unwrap_or_else(|| me.clone());
                        let at = minutes - i64::try_from(r * 4 + 1).unwrap_or(0);
                        b.message(&conv, &author, at.max(0), rng.pick(&REPLIES).unwrap_or(&""), Some(&root));
                    }
                }
            }
            if t == 0 {
                picture(&mut b, &conv, c);
            }
            // Most channels are read up to an hour or more ago; some are fully read.
            let read = if rng.chance(40) { 0 } else { i64::try_from(60 + rng.below(600)).unwrap_or(60) };
            b.read_until(&conv, read);
            if rng.chance(8)
                && let Some(c) = b.s.conversations.last_mut()
            {
                c.muted = true;
            }
        }
    }
    // The person keeps their own team's channels, two other teams' main channels and one
    // channel elsewhere that shares a name with one of theirs; the rest are a browse away.
    let general = CHANNELS.iter().position(|c| *c == "general").unwrap_or(0);
    let mut kept: Vec<ConversationId> = b.s.conversations.iter().filter(|c| c.id.as_str().starts_with("t0c")).map(|c| c.id.clone()).collect();
    kept.extend([format!("t1c{general}"), format!("t2c{general}"), "t1c3".to_string()].map(ConversationId::new));
    b.kept_in_sidebar(&kept);
    for i in 0..30 {
        let other = people[(i * 3) % people.len()].clone();
        let conv = b.conversation(&format!("d{i}"), ConversationKind::Direct, None, vec![me.clone(), other.clone()]);
        let n = 1 + rng.below(10);
        for k in 0..n {
            let author = if rng.chance(50) { me.clone() } else { other.clone() };
            let minutes = i64::try_from((n - k) * 45 + i * 13).unwrap_or(0);
            let body = rng.pick(&REPLIES).unwrap_or(&"").to_string();
            b.message(&conv, &author, minutes, &body, None);
        }
        let read = if rng.chance(50) { 0 } else { i64::try_from(30 + rng.below(200)).unwrap_or(30) };
        b.read_until(&conv, read);
    }
    for i in 0..10 {
        let mut members = vec![me.clone()];
        members.extend(people.iter().skip(i * 2).take(2 + i % 4).cloned());
        let topic = if i % 3 == 0 { Some(format!("{} crew", TEAMS[i % TEAMS.len()])) } else { None };
        let conv = b.conversation(&format!("g{i}"), ConversationKind::Group, topic.as_deref(), members.clone());
        for k in 0..(2 + rng.below(6)) {
            let author = rng.pick(&members).cloned().unwrap_or_else(|| me.clone());
            let body = format!("{} {}", rng.pick(&OPENERS).unwrap_or(&""), rng.pick(&TOPICS).unwrap_or(&""));
            b.message(&conv, &author, i64::try_from(k * 20 + i * 31 + 5).unwrap_or(5), &body, None);
        }
        b.read_until(&conv, i64::try_from(i * 40).unwrap_or(0));
    }
    // Meeting chats, made for meetings: mostly unread and of little interest; one mentions the
    // person; one is weeks old. After the rest, so the random sequence above stays as it was.
    let meetings = [
        ("Weekly sync", 30, false),
        ("Design review", 200, false),
        ("Customer call prep", 400, true),
        ("Vendor demo", 900, false),
        ("Quarterly planning", 60 * 24 * 20, false),
    ];
    for (i, (topic, minutes, mention)) in meetings.into_iter().enumerate() {
        let mut members = vec![me.clone()];
        members.extend(people.iter().skip(5 + i * 3).take(6).cloned());
        let conv = b.conversation(&format!("mt{i}"), ConversationKind::Group, Some(topic), members.clone());
        let author = members.get(1).cloned().unwrap_or_else(|| me.clone());
        b.message(
            &conv,
            &author,
            minutes,
            if mention { "@Sam Rivera can you bring the forecast numbers?" } else { "Meeting notes are in the shared document." },
            None,
        );
        if mention && let Some(m) = b.last_message_mut() {
            m.mentions.push(me.clone());
        }
        b.read_until(&conv, minutes + 10);
        if let Some(c) = b.s.conversations.last_mut() {
            c.meeting = true;
            c.meeting_url = Some(format!("https://meetings.example/join/mt{i}"));
        }
    }
    b.done()
}

/// Pictures on the newest post of each channel of the first team: one described, one not, one
/// described with a size. Added after the posts, so the random sequence stays as it was.
fn picture(b: &mut Builder, conv: &ConversationId, channel: usize) {
    let Some(m) = b.s.messages.iter_mut().rev().find(|m| &m.conversation == conv && m.reply_to.is_none()) else { return };
    let (alt, size) = match channel % 3 {
        0 => (Some("Whiteboard sketch of the release plan"), None),
        1 => (None, None),
        _ => (Some("Chart of build times this week"), Some((640, 360))),
    };
    match channel % 3 {
        1 => m.attachments.push(Attachment::File {
            name: "release-checklist.xlsx".into(),
            url: format!("https://files.example/{conv}/release-checklist.xlsx"),
            size: None,
        }),
        2 => m.attachments.push(Attachment::Card {
            title: Some("Build 482 passed".into()),
            text: "Branch: main\nDuration: 6 min".into(),
            actions: vec![CardAction { title: "Open build".into(), url: "https://ci.example/builds/482".into() }],
        }),
        _ => {}
    }
    m.images.push(ImageRef {
        id: ImageId::new(format!("fixture-image/{}/{}", conv, m.id)),
        alt: alt.map(str::to_string),
        width: size.map(|s: (u32, u32)| s.0),
        height: size.map(|s| s.1),
        link: None,
        preview: false,
    });
    // A PDF beside the sketch, with a picture of its first page.
    if channel.is_multiple_of(3) {
        let url = format!("https://files.example/{conv}/release-plan.pdf");
        m.attachments.push(Attachment::File { name: "release-plan.pdf".into(), url: url.clone(), size: None });
        m.images.push(ImageRef {
            id: ImageId::new(format!("fixture-image/{}/{}/release-plan.pdf", conv, m.id)),
            alt: Some("release-plan.pdf".into()),
            width: Some(306),
            height: Some(396),
            link: Some(url),
            preview: true,
        });
    }
}

/// Someone on their first day: one team, one channel, a welcome post, no chats. Exercises empty
/// states.
pub fn new_user() -> Scenario {
    let mut b = Builder::new(
        "new-user",
        "First day: one team, one channel with a welcome post, no chats yet.",
        "Written in hallway_fixtures::personas::new_user. Synthetic: invented names and text.",
    );
    let me = b.person("me", "Robin Okafor", Presence::Available);
    let host = b.person("p0", "Mira Larkspur", Presence::Available);
    let team = b.team("t0", "Everyone");
    let general = b.conversation("t0c0", ConversationKind::Channel { team }, Some("general"), vec![me, host.clone()]);
    b.message(&general, &host, 30, "Welcome aboard, Robin! This is the place for company-wide news. Say hi 👋", None);
    b.kept_in_sidebar(&[general]);
    b.done()
}

/// Right-to-left names, very long channel and person names, long messages and many emoji.
/// Exercises truncation, wrapping and bidirectional text.
pub fn rtl_long_names() -> Scenario {
    let mut b = Builder::new(
        "rtl-long-names",
        "Right-to-left names, very long channel and person names, long messages, many emoji.",
        "Written in hallway_fixtures::personas::rtl_long_names. Synthetic: invented names and text.",
    );
    let me = b.person("me", "Noor Haddad", Presence::Available);
    let a = b.person("p0", "ليلى عبد الرحمن", Presence::Busy);
    let h = b.person("p1", "יעל בן־דוד", Presence::Away);
    let long = b.person("p2", "Maximiliana Constantina von Oberhausen-Wittelsbach-Hohenlohe", Presence::Offline);
    let team = b.team("t0", "International Product Localisation and Accessibility Working Group");
    let ch = b.conversation(
        "t0c0",
        ConversationKind::Channel { team },
        Some("right-to-left-layout-and-bidirectional-text-review-for-the-quarterly-release"),
        vec![me.clone(), a.clone(), h.clone(), long.clone()],
    );
    let root = b.message(&ch, &a, 120, "مرحبا بالجميع! هل راجعتم التصميم الجديد للقائمة الجانبية؟ 🎨✨", None);
    b.message(&ch, &h, 100, "כן, נראה מצוין. יש בעיה קטנה עם יישור הטקסט במסכים צרים.", Some(&root));
    b.message(
        &ch,
        &long,
        90,
        "This is a deliberately long message to check wrapping: it goes on and on with a link-like text https://example.invalid/a/very/long/path/that/should/wrap/somewhere/sensible and mixed scripts مرحبا שלום hello 🙂🙂🙂🙂🙂🙂🙂🙂",
        None,
    );
    b.kept_in_sidebar(std::slice::from_ref(&ch));
    let dm = b.conversation("d0", ConversationKind::Direct, None, vec![me.clone(), long.clone()]);
    b.message(&dm, &long, 10, "🎉🎉🎉 Congratulations on the launch! 🚀🚀🚀", None);
    let group = b.conversation("g0", ConversationKind::Group, None, vec![me, a, h.clone(), long]);
    b.message(&group, &h, 5, "שלום לכולם", None);
    b.done()
}

/// A very large organisation on its first run: 60 teams with 30 channels each and 400 chats,
/// most of them old, and nothing kept in the sidebar yet. Exercises the empty sidebar, browsing
/// thousands of channels and the cost of a large account.
pub fn big_org() -> Scenario {
    let mut b = Builder::new(
        "big-org",
        "A very large organisation on a first run: 1,800 channels, 400 chats (most old), an empty sidebar.",
        "Generated by hallway_fixtures::personas::big_org (seed 11). Synthetic: invented names and text.",
    );
    let mut rng = Rng::new(11);
    let me = b.person("me", "Alex Moreno", Presence::Available);
    let mut people = Vec::new();
    for i in 0..200 {
        let name = format!("{} {}", FIRST[i % FIRST.len()], LAST[(i * 7 + i / FIRST.len()) % LAST.len()]);
        people.push(b.person(&format!("p{i}"), &name, Presence::Unknown));
    }
    for t in 0..60 {
        let team = b.team(&format!("t{t}"), &format!("{} {}", TEAMS[t % TEAMS.len()], t / TEAMS.len() + 1));
        for c in 0..30 {
            let round = c / CHANNELS.len();
            let name = if round == 0 { CHANNELS[c].to_string() } else { format!("{}-{}", CHANNELS[c % CHANNELS.len()], round + 1) };
            let conv = b.conversation(&format!("t{t}c{c}"), ConversationKind::Channel { team: team.clone() }, Some(&name), vec![me.clone()]);
            // One channel has a long history, read in pages; a few have recent posts; most are quiet.
            if t == 0 && c == 0 {
                for k in 0..180i64 {
                    let author = people[usize::try_from(k).unwrap_or(0) % people.len()].clone();
                    let body = format!("{} {}", rng.pick(&OPENERS).unwrap_or(&""), rng.pick(&TOPICS).unwrap_or(&""));
                    b.message(&conv, &author, (180 - k) * 97, &body, None);
                }
                b.read_until(&conv, 0);
            } else if rng.chance(5) {
                let author = rng.pick(&people).cloned().unwrap_or_else(|| me.clone());
                let body = format!("{} {}", rng.pick(&OPENERS).unwrap_or(&""), rng.pick(&TOPICS).unwrap_or(&""));
                b.message(&conv, &author, i64::try_from(rng.below(600)).unwrap_or(0), &body, None);
            }
        }
    }
    for i in 0..400 {
        let other = people[i % people.len()].clone();
        let conv = b.conversation(&format!("d{i}"), ConversationKind::Direct, None, vec![me.clone(), other.clone()]);
        // One chat in ten is from the last week; the rest are months old.
        let minutes = if i % 10 == 0 { i64::try_from(30 + i * 20).unwrap_or(0) } else { i64::try_from(60 * 24 * (40 + i)).unwrap_or(0) };
        b.message(&conv, &other, minutes, rng.pick(&REPLIES).unwrap_or(&""), None);
        b.read_until(&conv, 0);
    }
    b.done()
}

/// A small organisation whose first send fails: exercises pending and failed messages.
pub fn flaky_network() -> Scenario {
    let mut s = new_user();
    s.name = "flaky-network".into();
    s.description = "The new-user account on a flaky network: the first send fails once.".into();
    s.provenance = "personas::new_user with fail_once = [send]. Synthetic.".into();
    s.fail_once = vec!["send".into()];
    s
}

#[cfg(test)]
mod tests {
    use super::{NAMES, by_name};

    #[test]
    fn every_persona_is_consistent() {
        for name in NAMES {
            let s = by_name(name).unwrap();
            s.check().unwrap();
            assert_eq!(s.name, name);
        }
    }

    #[test]
    fn busy_org_is_dense() {
        let s = by_name("busy-org").unwrap();
        assert!(s.conversations.len() > 150);
        assert!(s.messages.iter().any(|m| m.reply_to.is_some()));
        assert!(s.messages.iter().any(|m| m.mentions.contains(&s.me)));
    }
}
