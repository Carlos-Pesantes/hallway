//! The fixture provider: the provider contract answered from a [`Scenario`], with no network.

use std::collections::HashMap;

use chrono::Duration;
use hallway_model::{Conversation, ConversationId, ConversationKind, ImageId, ImageRef, Message, MessageId, PersonId, Reaction};
use hallway_provider::{CapabilitySet, PROTOCOL_VERSION, Provider, ProviderEvent, ProviderInfo, ProviderRequest};

use crate::Scenario;

/// Answers requests from a scenario. Sent messages get ids `sent-1`, `sent-2`, … and times one
/// second apart after the scenario's "now", so runs are reproducible.
pub struct FixtureProvider {
    scenario: Scenario,
    capabilities: CapabilitySet,
    sent: u64,
    fail_once: Vec<String>,
    incoming: Vec<ProviderEvent>,
    /// What `saveSettings` kept.
    settings: Option<serde_json::Value>,
    /// Inline images sent via `ProviderRequest::Send { images, .. }`, keyed by synthetic `ImageId`.
    uploaded_images: HashMap<ImageId, (String, Vec<u8>)>,
}

impl FixtureProvider {
    pub fn new(scenario: Scenario) -> Self {
        let capabilities = CapabilitySet::of(&scenario.capabilities);
        let fail_once = scenario.fail_once.clone();
        let settings = scenario.settings.clone();
        Self { scenario, capabilities, sent: 0, fail_once, incoming: Vec::new(), settings, uploaded_images: HashMap::new() }
    }

    /// The settings kept with the account, as the last `saveSettings` left them.
    pub fn settings(&self) -> Option<&serde_json::Value> {
        self.settings.as_ref()
    }

    /// Start with these settings kept, as another device would have left them.
    pub fn keep_settings(&mut self, settings: serde_json::Value) {
        self.settings = Some(settings);
    }

    pub fn scenario(&self) -> &Scenario {
        &self.scenario
    }

    /// Someone else posts `message`; it is reported at the next [`Provider::poll`].
    pub fn arrive(&mut self, message: Message) {
        self.scenario.messages.push(message.clone());
        self.incoming.push(ProviderEvent::MessagePosted { message, client_ref: None });
    }

    fn fails(&mut self, request: &ProviderRequest) -> bool {
        match self.fail_once.iter().position(|r| r == request.name()) {
            Some(i) => {
                self.fail_once.remove(i);
                true
            }
            None => false,
        }
    }

    /// The conversations with the summary a network provider gives: when the newest message
    /// arrived and when the person last read, so the engine loads only what it needs.
    fn summarised(&self) -> Vec<Conversation> {
        let mut out = self.scenario.conversations.clone();
        for c in &mut out {
            let msgs = self.messages_of(&c.id);
            c.last_activity = c.last_activity.or_else(|| msgs.last().map(|m| m.sent));
            c.last_message = c.last_message.clone().or_else(|| {
                msgs.iter()
                    .rev()
                    .find(|m| !m.deleted && m.reply_to.is_none())
                    .map(|m| hallway_model::LastMessage { author: Some(m.author.clone()), text: m.body.clone() })
            });
            let read = c.last_read.as_ref().and_then(|r| msgs.iter().find(|m| &m.id == r)).map(|m| m.sent);
            c.last_read_at = c.last_read_at.or(read);
        }
        out
    }

    fn messages_of(&self, conversation: &ConversationId) -> Vec<Message> {
        let mut v: Vec<Message> = self.scenario.messages.iter().filter(|m| &m.conversation == conversation).cloned().collect();
        v.sort_by(|a, b| a.sent.cmp(&b.sent).then_with(|| a.id.cmp(&b.id)));
        v
    }

    fn load(&self, conversation: &ConversationId, before: Option<&MessageId>, limit: u32) -> ProviderEvent {
        let all = self.messages_of(conversation);
        let end = match before {
            None => all.len(),
            Some(b) => match all.iter().position(|m| &m.id == b) {
                Some(i) => i,
                None => {
                    return ProviderEvent::MessagesFailed { conversation: conversation.clone(), error: format!("no message {b} in {conversation}") };
                }
            },
        };
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let start = end.saturating_sub(limit);
        ProviderEvent::Messages { conversation: conversation.clone(), messages: all[start..end].to_vec(), complete: start == 0 }
    }

    /// Change one of the person's own messages, as a service would refuse anyone else's.
    fn change(&mut self, name: &str, message: &MessageId, f: impl FnOnce(&mut Message)) -> Vec<ProviderEvent> {
        let me = self.scenario.me.clone();
        let failed = |error: &str| ProviderEvent::Failed { request: name.into(), client_ref: Some(message.to_string()), error: error.into() };
        match self.scenario.messages.iter_mut().find(|m| &m.id == message) {
            Some(m) if m.author == me => {
                f(m);
                vec![ProviderEvent::MessageChanged { message: m.clone() }]
            }
            Some(_) => vec![failed("only the person who sent a message can change it")],
            None => vec![failed("no such message")],
        }
    }

    fn react(&mut self, message: &MessageId, emoji: &str, on: bool) -> Option<ProviderEvent> {
        let me = self.scenario.me.clone();
        let m = self.scenario.messages.iter_mut().find(|m| &m.id == message)?;
        match (m.reactions.iter_mut().find(|r| r.emoji == emoji), on) {
            (Some(r), true) => {
                if !r.by.contains(&me) {
                    r.by.push(me);
                }
            }
            (Some(r), false) => r.by.retain(|p| p != &me),
            (None, true) => m.reactions.push(Reaction::new(emoji, vec![me])),
            (None, false) => {}
        }
        m.reactions.retain(|r| !r.by.is_empty());
        Some(ProviderEvent::MessageChanged { message: m.clone() })
    }
}

impl FixtureProvider {
    /// The one-to-one chat with one person (made when there is none), or a group chat with more.
    fn start_chat(&mut self, people: &[PersonId], client_ref: &str) -> Vec<ProviderEvent> {
        let me = self.scenario.me.clone();
        let mut members = vec![me.clone()];
        members.extend(people.iter().filter(|p| **p != me).cloned());
        let direct = members.len() == 2;
        let found = self
            .scenario
            .conversations
            .iter()
            .find(|c| direct && matches!(c.kind, ConversationKind::Direct) && !c.meeting && members.iter().all(|m| c.members.contains(m)));
        let conversation = match found {
            Some(c) => c.clone(),
            None => {
                let c = Conversation {
                    id: ConversationId::new(format!("new-{}", members.iter().map(PersonId::as_str).collect::<Vec<_>>().join("-"))),
                    kind: if direct { ConversationKind::Direct } else { ConversationKind::Group },
                    name: None,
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
                };
                self.scenario.conversations.push(c.clone());
                c
            }
        };
        let id = conversation.id.clone();
        vec![
            ProviderEvent::Conversations { conversations: vec![conversation], last: false, missing: false },
            ProviderEvent::ChatStarted { client_ref: client_ref.to_string(), conversation: id },
        ]
    }
}

impl Provider for FixtureProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "fixtures".into(),
            name: format!("Fixtures: {}", self.scenario.name),
            protocol_version: PROTOCOL_VERSION,
            capabilities: self.capabilities.clone(),
        }
    }

    fn handle(&mut self, request: &ProviderRequest) -> Vec<ProviderEvent> {
        if !self.capabilities.has(request.capability()) {
            return vec![ProviderEvent::Unsupported { request: request.name().into(), capability: request.capability() }];
        }
        if self.fails(request) {
            let client_ref = match request {
                ProviderRequest::Send { client_ref, .. }
                | ProviderRequest::SendFile { client_ref, .. }
                | ProviderRequest::StartChat { client_ref, .. } => Some(client_ref.clone()),
                ProviderRequest::EditMessage { message, .. } | ProviderRequest::DeleteMessage { message, .. } => Some(message.to_string()),
                _ => None,
            };
            return vec![ProviderEvent::Failed { request: request.name().into(), client_ref, error: "the network is unavailable".into() }];
        }
        match request {
            // Availability here doesn't change by itself.
            ProviderRequest::WatchPresence { .. } => Vec::new(),
            // New messages come only when a test says (`arrive`).
            ProviderRequest::WatchConversations { .. } => Vec::new(),
            ProviderRequest::EditMessage { message, body, mentions, channel_mentions, .. } => {
                let (rewritten, recorded) = apply_channel_mentions(&self.scenario, body, channel_mentions);
                self.change("editMessage", message, |m| {
                    m.body = rewritten;
                    let mut ids: Vec<PersonId> = Vec::new();
                    for mention in mentions {
                        if !ids.contains(&mention.person) {
                            ids.push(mention.person.clone());
                        }
                    }
                    m.mentions = ids;
                    m.channel_mentions = recorded;
                    m.edited = true;
                })
            }
            ProviderRequest::DeleteMessage { message, .. } => self.change("deleteMessage", message, |m| {
                m.body.clear();
                m.deleted = true;
            }),
            // Everything is in the snapshot already.
            // Everything is in the snapshot here: nothing older to come.
            ProviderRequest::ListConversations { .. } => {
                vec![
                    ProviderEvent::Conversations { conversations: Vec::new(), last: true, missing: false },
                    ProviderEvent::ChatHistory { more: false },
                ]
            }
            ProviderRequest::MoreChats => vec![ProviderEvent::ChatHistory { more: false }],
            ProviderRequest::Snapshot => vec![ProviderEvent::Snapshot {
                me: self.scenario.me.clone(),
                people: self.scenario.people.clone(),
                teams: self.scenario.teams.clone(),
                conversations: self.summarised(),
            }],
            ProviderRequest::LoadMessages { conversation, before, limit } => vec![self.load(conversation, before.as_ref(), *limit)],
            ProviderRequest::SendFile { conversation, name, bytes, text, reply_to, client_ref } => {
                if !self.scenario.conversations.iter().any(|c| &c.id == conversation) {
                    return vec![ProviderEvent::Failed {
                        request: "sendFile".into(),
                        client_ref: Some(client_ref.clone()),
                        error: format!("no conversation {conversation}"),
                    }];
                }
                self.sent += 1;
                let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '-' }).collect();
                let message = Message {
                    id: MessageId::new(format!("sent-{}", self.sent)),
                    conversation: conversation.clone(),
                    author: self.scenario.me.clone(),
                    sent: self.scenario.now + Duration::seconds(i64::try_from(self.sent).unwrap_or(0)),
                    body: text.clone(),
                    reply_to: reply_to.clone(),
                    quotes: None,
                    mentions: Vec::new(),
                    channel_mentions: Vec::new(),
                    reactions: Vec::new(),
                    images: Vec::new(),
                    attachments: vec![hallway_model::Attachment::File {
                        name: name.clone(),
                        url: format!("https://files.example/shared/{safe}"),
                        size: u64::try_from(bytes.len()).ok(),
                    }],
                    edited: false,
                    deleted: false,
                    web_url: None,
                    call_event: None,
                };
                self.scenario.messages.push(message.clone());
                vec![ProviderEvent::MessagePosted { message, client_ref: Some(client_ref.clone()) }]
            }
            ProviderRequest::Search { query, id } => {
                let q = hallway_model::search::parse(query);
                let name_of = |p: &hallway_model::PersonId| {
                    self.scenario.people.iter().find(|x| &x.id == p).map_or_else(|| p.to_string(), |x| x.display_name.clone())
                };
                let place = |c: &ConversationId| {
                    self.scenario.conversations.iter().find(|x| &x.id == c).map_or_else(String::new, |x| {
                        x.name
                            .clone()
                            .unwrap_or_else(|| x.members.iter().filter(|m| **m != self.scenario.me).map(&name_of).collect::<Vec<_>>().join(", "))
                    })
                };
                let mut messages: Vec<Message> = self
                    .scenario
                    .messages
                    .iter()
                    .filter(|m| q.matches(m, &place(&m.conversation), &name_of(&m.author), &|t| t.date_naive()))
                    .cloned()
                    .collect();
                messages.sort_by_key(|m| std::cmp::Reverse(m.sent));
                messages.truncate(25);
                vec![ProviderEvent::SearchResults { id: *id, messages }]
            }
            ProviderRequest::SetPresence { presence, .. } => {
                let me = self.scenario.me.clone();
                let Some(p) = self.scenario.people.iter_mut().find(|p| p.id == me) else { return Vec::new() };
                // Automatic: the fixtures show the person as available.
                p.presence = if *presence == hallway_model::Presence::Unknown { hallway_model::Presence::Available } else { *presence };
                p.activity = None;
                vec![ProviderEvent::People { people: vec![p.clone()] }]
            }
            ProviderRequest::SetStatus { text, until } => {
                let me = self.scenario.me.clone();
                let Some(p) = self.scenario.people.iter_mut().find(|p| p.id == me) else { return Vec::new() };
                p.status_text.clone_from(text);
                p.status_expires_at = *until;
                vec![ProviderEvent::People { people: vec![p.clone()] }]
            }
            ProviderRequest::CreateReminder { text, at } => {
                vec![ProviderEvent::Confirmed {
                    request: "createReminder".into(),
                    detail: format!("Reminder set: {text} ({})", at.format("%Y-%m-%d %H:%M UTC")),
                }]
            }
            ProviderRequest::CreateMeeting { conversation, subject, reply_to, auto_join } => {
                self.sent += 1;
                vec![ProviderEvent::MeetingCreated {
                    conversation: conversation.clone(),
                    subject: subject.clone(),
                    url: format!("https://teams.microsoft.com/l/meetup-join/fixtures-{}", self.sent),
                    reply_to: reply_to.clone(),
                    auto_join: *auto_join,
                }]
            }
            ProviderRequest::FindPeople { query } => {
                // The scenario's people stand for the organisation's directory.
                let q = query.trim().to_lowercase();
                let people = self.scenario.people.iter().filter(|p| !q.is_empty() && p.display_name.to_lowercase().contains(&q)).cloned().collect();
                vec![ProviderEvent::People { people }]
            }
            ProviderRequest::StartChat { people, client_ref } => self.start_chat(people, client_ref),
            ProviderRequest::HideChat { .. } => {
                vec![ProviderEvent::Confirmed { request: "hideChat".into(), detail: "Chat hidden.".into() }]
            }
            ProviderRequest::LoadProfile { person } => {
                let display_name =
                    self.scenario.people.iter().find(|p| &p.id == person).map_or_else(|| person.to_string(), |p| p.display_name.clone());
                let handle: String = display_name
                    .to_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '.' })
                    .collect::<String>()
                    .trim_matches('.')
                    .to_string();
                let profile = hallway_model::PersonProfile {
                    id: person.clone(),
                    display_name,
                    job_title: Some("Product Designer".into()),
                    department: Some("Studio".into()),
                    office_location: Some("Building 2".into()),
                    mail: (!handle.is_empty()).then(|| format!("{handle}@example.test")),
                    user_principal_name: (!handle.is_empty()).then(|| format!("{handle}@example.test")),
                };
                vec![ProviderEvent::Profile { profile }]
            }
            ProviderRequest::LoadPinned { conversation } => {
                vec![ProviderEvent::Pinned { conversation: conversation.clone(), messages: Vec::new() }]
            }
            ProviderRequest::LoadChannelDetails { conversation } => {
                let conv = self.scenario.conversations.iter().find(|c| &c.id == conversation);
                let name = conv.and_then(|c| c.name.as_deref()).unwrap_or("Channel");
                let members: Vec<hallway_model::Person> = conv
                    .map(|c| c.members.iter().filter_map(|id| self.scenario.people.iter().find(|p| &p.id == id).cloned()).collect())
                    .unwrap_or_default();
                let mut files: Vec<hallway_model::ChannelFile> = Vec::new();
                for m in self.scenario.messages.iter().filter(|m| &m.conversation == conversation && !m.deleted) {
                    let by = self.scenario.people.iter().find(|p| p.id == m.author).map(|p| p.display_name.clone());
                    for a in &m.attachments {
                        if let hallway_model::Attachment::File { name, url, size } = a
                            && !files.iter().any(|f| &f.url == url)
                        {
                            files.push(hallway_model::ChannelFile {
                                name: name.clone(),
                                url: url.clone(),
                                size: *size,
                                folder: false,
                                modified_by: by.clone(),
                            });
                        }
                    }
                }
                let details = hallway_model::ChannelDetails {
                    conversation: conversation.clone(),
                    description: Some(format!("Discussion and files for {name}.")),
                    membership_type: Some("standard".into()),
                    web_url: None,
                    members,
                    members_note: None,
                    files,
                    files_note: None,
                };
                vec![ProviderEvent::ChannelDetails { details }]
            }
            ProviderRequest::LoadSettings => vec![ProviderEvent::Settings { settings: self.settings.clone() }],
            ProviderRequest::SaveSettings { settings } => {
                self.settings = Some(settings.clone());
                Vec::new()
            }
            ProviderRequest::LoadImage { id } => {
                if let Some((media_type, bytes)) = self.uploaded_images.get(id) {
                    return vec![ProviderEvent::Image { id: id.clone(), media_type: Some(media_type.clone()), bytes: bytes.clone() }];
                }
                let size = if id.as_str().starts_with("fixture-avatar/") {
                    Some((96, 96))
                } else {
                    self.scenario.messages.iter().flat_map(|m| &m.images).find(|i| &i.id == id).and_then(|i| i.width.zip(i.height))
                };
                vec![crate::pictures::answer(id, size)]
            }
            ProviderRequest::LoadPreview { url } => vec![fixture_preview(&self.scenario, url)],
            ProviderRequest::Send { conversation, body, mentions, channel_mentions, images, reply_to, quotes, client_ref } => {
                if !self.scenario.conversations.iter().any(|c| &c.id == conversation) {
                    return vec![ProviderEvent::Failed {
                        request: "send".into(),
                        client_ref: Some(client_ref.clone()),
                        error: format!("no conversation {conversation}"),
                    }];
                }
                self.sent += 1;
                let (rewritten, recorded_channels) = apply_channel_mentions(&self.scenario, body, channel_mentions);
                let mut mentioned: Vec<PersonId> = Vec::new();
                for m in mentions {
                    if !mentioned.contains(&m.person) {
                        mentioned.push(m.person.clone());
                    }
                }
                for p in &self.scenario.people {
                    if rewritten.contains(&format!("@{}", p.display_name)) && !mentioned.contains(&p.id) {
                        mentioned.push(p.id.clone());
                    }
                }
                let mut image_refs = Vec::with_capacity(images.len());
                for (idx, img) in images.iter().enumerate() {
                    let img_id = ImageId::new(format!("fixture-inline/sent-{}-{}", self.sent, idx + 1));
                    self.uploaded_images.insert(img_id.clone(), (img.content_type.clone(), img.bytes.clone()));
                    image_refs.push(ImageRef { id: img_id, alt: Some(img.name.clone()), width: None, height: None, link: None, preview: false });
                }
                let message = Message {
                    id: MessageId::new(format!("sent-{}", self.sent)),
                    conversation: conversation.clone(),
                    author: self.scenario.me.clone(),
                    sent: self.scenario.now + Duration::seconds(i64::try_from(self.sent).unwrap_or(0)),
                    body: rewritten,
                    reply_to: reply_to.clone(),
                    quotes: quotes.clone(),
                    mentions: mentioned,
                    channel_mentions: recorded_channels,
                    reactions: Vec::new(),
                    images: image_refs,
                    attachments: Vec::new(),
                    edited: false,
                    deleted: false,
                    web_url: None,
                    call_event: None,
                };
                self.scenario.messages.push(message.clone());
                vec![ProviderEvent::MessagePosted { message, client_ref: Some(client_ref.clone()) }]
            }
            ProviderRequest::React { message, emoji, on, .. } => self.react(message, emoji, *on).into_iter().collect(),
            ProviderRequest::MarkUnread { conversation, from } => {
                if let Some(c) = self.scenario.conversations.iter_mut().find(|c| &c.id == conversation) {
                    c.last_read = None;
                    c.last_read_at = Some(*from - chrono::Duration::milliseconds(1));
                }
                Vec::new()
            }
            ProviderRequest::MarkRead { conversation, message } => {
                if let Some(c) = self.scenario.conversations.iter_mut().find(|c| &c.id == conversation) {
                    c.last_read = Some(message.clone());
                    c.last_read_at = None;
                }
                vec![ProviderEvent::ReadMarked { conversation: conversation.clone(), message: message.clone() }]
            }
        }
    }

    fn poll(&mut self) -> Vec<ProviderEvent> {
        std::mem::take(&mut self.incoming)
    }
}

/// Rewrite cross-channel `#channel` links into Teams deep links (using Teams' native channel
/// display name, without `#`) and record current-channel notification mentions on the fixture
/// message, mirroring Microsoft Graph.
fn apply_channel_mentions(
    scenario: &Scenario,
    body: &str,
    channel_mentions: &[hallway_model::OutgoingChannelMention],
) -> (String, Vec<hallway_model::ChannelMention>) {
    let mut out = body.to_string();
    let mut recorded = Vec::new();
    for cm in channel_mentions {
        let conv = scenario.conversations.iter().find(|c| c.id == cm.conversation);
        let display_name = conv.and_then(|c| c.name.clone()).or_else(|| cm.display_name.clone()).unwrap_or_else(|| cm.text.clone());
        let token = format!("#{}", cm.text);
        if cm.notify {
            let native = format!("#{display_name}");
            out = out.replacen(&token, &native, 1);
            recorded.push(hallway_model::ChannelMention { id: Some(cm.conversation.to_string()), text: display_name, kind: Some("channel".into()) });
        } else {
            let team_name = conv
                .and_then(|c| c.team())
                .and_then(|tid| scenario.teams.iter().find(|t| &t.id == tid))
                .map(|t| t.name.as_str())
                .filter(|n| !n.is_empty());
            let is_primary = conv.is_some_and(|c| c.primary) || display_name.eq_ignore_ascii_case("general");
            let label = match (is_primary, team_name) {
                (true, Some(t)) if !t.eq_ignore_ascii_case(&display_name) => format!("{t} - {display_name}"),
                _ => display_name.clone(),
            };
            let url_name: String = display_name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '-' }).collect();
            let link = format!("<https://teams.microsoft.com/l/channel/{}/{url_name}|{label}>", cm.conversation);
            out = out.replacen(&token, &link, 1);
        }
    }
    (out, recorded)
}

/// Synthetic preview for SharePoint/OneDrive links and Teams message deep links in scenarios.
fn fixture_preview(scenario: &Scenario, url: &str) -> ProviderEvent {
    if let Some(rest) =
        url.strip_prefix("https://teams.microsoft.com/l/message/").or_else(|| url.strip_prefix("https://teams.cloud.microsoft/l/message/"))
    {
        let mut segs = rest.split(['?', '#']).next().unwrap_or_default().split('/');
        let _conv = segs.next();
        let msg_id = segs.next().unwrap_or_default();
        if let Some(m) = scenario.messages.iter().find(|m| m.id.as_str() == msg_id) {
            let author = scenario.people.iter().find(|p| p.id == m.author).map_or("Colleague", |p| p.display_name.as_str());
            let plain = hallway_model::markup::plain(&m.body);
            let compact = plain.split_whitespace().collect::<Vec<_>>().join(" ");
            return ProviderEvent::LinkPreview {
                preview: hallway_model::LinkPreview {
                    url: url.to_string(),
                    title: author.to_string(),
                    subtitle: (!compact.is_empty()).then_some(compact),
                    site: Some("Teams message".into()),
                    image: None,
                    size: None,
                    markdown: None,
                    markdown_error: None,
                },
            };
        }
        return ProviderEvent::LinkPreviewFailed { url: url.to_string() };
    }
    let host = url.strip_prefix("https://").unwrap_or_default().split(['/', '?', '#']).next().unwrap_or_default().to_ascii_lowercase();
    if host.ends_with(".sharepoint.com") || host.ends_with(".sharepoint.us") || host == "1drv.ms" || host == "onedrive.live.com" {
        let name = url.split(['?', '#']).next().and_then(|p| p.rsplit('/').find(|s| !s.is_empty())).unwrap_or("document.pdf").to_string();
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        let is_md = hallway_model::is_markdown_name(&name);
        let kind = match ext.as_str() {
            "pdf" => Some("PDF"),
            "doc" | "docx" => Some("Word"),
            "ppt" | "pptx" => Some("PowerPoint"),
            "xls" | "xlsx" => Some("Excel"),
            "loop" => Some("Loop"),
            "md" | "markdown" | "mdown" | "mkd" => Some("Markdown"),
            _ => None,
        };
        let size = if is_md { 1_840u64 } else { 430_080u64 };
        let subtitle = match kind {
            Some(k) => format!("{k} · {} · Updated by Ada", hallway_model::format_bytes(size)),
            None => format!("{} · Updated by Ada", hallway_model::format_bytes(size)),
        };
        let image = (!is_md).then_some(()).and(kind).map(|_| hallway_model::ImageRef {
            id: hallway_model::ImageId::new(format!("fixture-image/preview/{name}")),
            alt: Some(name.clone()),
            width: Some(306),
            height: Some(396),
            link: Some(url.to_string()),
            preview: true,
        });
        let markdown = is_md.then(|| {
            format!(
                "# {}\n\nA **formatted** preview for `{name}` with _inline_ styles and [a link](https://example.com/docs).\n\n## Checklist\n\n- [x] Verify **Graph** content fetch\n- [ ] Review `deployment.yaml`\n\n| Service | Owner | Status |\n| --- | --- | --- |\n| Graph API | Platform | Ready |\n| Desktop UI | Client | Shipped |\n\n> Keep release notes concise.\n\n```toml\n[release]\nchannel = \"stable\"\n```\n",
                name.trim_end_matches(".md").replace(['-', '_'], " ")
            )
        });
        return ProviderEvent::LinkPreview {
            preview: hallway_model::LinkPreview {
                url: url.to_string(),
                title: name,
                subtitle: Some(subtitle),
                site: Some(if host.contains("-my.sharepoint.") || host == "1drv.ms" { "OneDrive".into() } else { "SharePoint".into() }),
                image,
                size: Some(size),
                markdown,
                markdown_error: None,
            },
        };
    }
    ProviderEvent::LinkPreviewFailed { url: url.to_string() }
}
