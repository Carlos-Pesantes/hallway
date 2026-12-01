//! Microsoft Graph change-notification subscription manager (`includeResourceData: true`) driven
//! by an external [`RelayFeed`] (SSE stream in `crates/net` or `crates/web`, or a scripted feed
//! in tests).
//!
//! Pure state machine with zero I/O of its own: all Graph calls go through `GraphProvider::start`
//! and all decryption uses the client's in-memory [`EphemeralKey`].

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use hallway_http::Request;
use hallway_model::ConversationId;
use hallway_provider::ProviderEvent;
use hallway_relay_protocol::{EphemeralKey, GraphNotification, GraphNotificationEnvelope};
use serde_json::json;
use subtle::ConstantTimeEq;

use super::{GraphProvider, Job, PRESENCE_BATCH, Target, channel_id, seg};
use crate::{map, wire};

/// Requested lifetime of every Graph subscription (under the 60-minute cap for presence and
/// short enough that crashed/sleeping clients auto-expire cleanly).
const SUBSCRIPTION_TTL_MINUTES: i64 = 55;
/// Renew subscriptions this many minutes before expiry.
const RENEW_BEFORE_MINUTES: i64 = 15;
/// Maximum concurrent per-chat subscriptions when `/users/{me}/chats/getAllMessages` is refused.
const MAX_CHAT_SUBS: usize = 12;
/// Maximum concurrent channel subscriptions to protect tenant-wide subscription quotas.
const MAX_CHANNEL_SUBS: usize = 12;
/// Fallback safety-net polling interval (seconds) for conversations covered by a live subscription.
pub(super) const RELAY_CONVERSATION_SAFETY_SECONDS: i64 = 300;
/// Fallback safety-net polling interval (seconds) for presence covered by a live subscription.
pub(super) const RELAY_PRESENCE_SAFETY_SECONDS: i64 = 600;

/// Events delivered from the relay SSE client to [`GraphProvider`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelayInput {
    /// Connected to the relay and ready to receive webhooks at `hook_url`.
    Ready { hook_url: String },
    /// Temporarily disconnected (reconnecting); fallback polling resumes automatically.
    Reconnecting { reason: String },
    /// Relay stopped or disabled.
    Disconnected,
    /// Raw Microsoft Graph webhook JSON envelope delivered over SSE.
    Notification { payload: String },
    /// Relay reported a replay gap or slow-consumer lag; trigger an immediate catch-up check.
    Resync { reason: String },
}

/// Non-blocking stream of relay events polled by [`GraphProvider::poll`].
pub trait RelayFeed: Send {
    fn poll(&mut self) -> Vec<RelayInput>;
}

/// Live relay diagnostic state surfaced to settings and diagnostics.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RelayStatus {
    #[default]
    Off,
    Connecting,
    Live {
        subscriptions: usize,
        presence: bool,
        chats_all: bool,
        chats: usize,
        channels: usize,
    },
    Reconnecting {
        reason: String,
    },
}

/// Logical resource a Graph subscription watches.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum SubTarget {
    Presence,
    ChatsAll,
    Chat(ConversationId),
    Channel(ConversationId),
}

#[derive(Clone, Debug)]
struct ActiveSub {
    id: String,
    target: SubTarget,
    client_state: String,
    expires_at: DateTime<Utc>,
    renewing: bool,
}

#[derive(Default)]
pub(super) struct RelayState {
    feed: Option<Box<dyn RelayFeed>>,
    crypto_seed: [u8; 32],
    key: Option<EphemeralKey>,
    key_failed: bool,
    hook_url: Option<String>,
    connected: bool,
    reconnecting: Option<String>,
    next_seq: u64,
    active: HashMap<String, ActiveSub>,
    by_target: HashMap<SubTarget, String>,
    pending: HashSet<SubTarget>,
    refused: HashSet<SubTarget>,
    chats_all_refused: bool,
    presence_covered: Vec<String>,
}

impl RelayState {
    pub(super) fn attach(&mut self, feed: Box<dyn RelayFeed>, crypto_seed: [u8; 32]) {
        self.feed = Some(feed);
        self.crypto_seed = crypto_seed;
        self.key = None;
        self.key_failed = false;
        self.connected = false;
        self.reconnecting = None;
    }

    pub(super) fn configured(&self) -> bool {
        self.feed.is_some()
    }

    pub(super) fn is_live(&self) -> bool {
        self.connected && !self.active.is_empty()
    }

    pub(super) fn covers_presence(&self) -> bool {
        self.connected && self.by_target.contains_key(&SubTarget::Presence)
    }

    pub(super) fn covers_conversation(&self, conv: &ConversationId) -> bool {
        if !self.connected {
            return false;
        }
        if self.by_target.contains_key(&SubTarget::Channel(conv.clone())) || self.by_target.contains_key(&SubTarget::Chat(conv.clone())) {
            return true;
        }
        !conv.as_str().contains('/') && self.by_target.contains_key(&SubTarget::ChatsAll)
    }

    pub(super) fn status(&self) -> RelayStatus {
        if self.feed.is_none() {
            return RelayStatus::Off;
        }
        if let Some(reason) = &self.reconnecting {
            return RelayStatus::Reconnecting { reason: reason.clone() };
        }
        if !self.connected {
            return RelayStatus::Connecting;
        }
        let presence = self.by_target.contains_key(&SubTarget::Presence);
        let chats_all = self.by_target.contains_key(&SubTarget::ChatsAll);
        let chats = self.by_target.keys().filter(|k| matches!(k, SubTarget::Chat(_))).count();
        let channels = self.by_target.keys().filter(|k| matches!(k, SubTarget::Channel(_))).count();
        RelayStatus::Live { subscriptions: self.active.len(), presence, chats_all, chats, channels }
    }

    fn next_client_state(&mut self) -> String {
        self.next_seq = self.next_seq.saturating_add(1);
        let mut raw = [0u8; 24];
        raw[..16].copy_from_slice(&self.crypto_seed[..16]);
        raw[16..24].copy_from_slice(&self.next_seq.to_be_bytes());
        // Mix seed bytes with sequence number via simple XOR/rotate fold + hex for URL-safe state.
        let mut state = String::with_capacity(48);
        for (i, b) in raw.iter().enumerate() {
            let mixed = b ^ self.crypto_seed[(i + 13) % 32].wrapping_add(self.next_seq as u8);
            state.push_str(&format!("{mixed:02x}"));
        }
        state
    }
}

impl GraphProvider {
    /// Attach a [`RelayFeed`] and 32-byte random seed (from OS/browser CSPRNG) to enable live
    /// Graph webhook push notifications with client-side E2E decryption.
    #[must_use]
    pub fn with_relay(mut self, feed: Box<dyn RelayFeed>, crypto_seed: [u8; 32]) -> Self {
        self.relay.attach(feed, crypto_seed);
        self
    }

    /// Current live-update relay status for diagnostics and settings UI.
    pub fn relay_status(&self) -> RelayStatus {
        self.relay.status()
    }

    /// Queue best-effort `DELETE /v1.0/subscriptions/{id}` for every active subscription on quit.
    pub fn shutdown_subscriptions(&mut self) {
        let ids: Vec<String> = self.relay.active.keys().cloned().collect();
        self.relay.active.clear();
        self.relay.by_target.clear();
        self.relay.pending.clear();
        for id in ids {
            let url = self.url(&format!("/subscriptions/{}", seg(&id)));
            self.start(Job::DeleteSubscription, Request::delete(url));
        }
    }

    pub(super) fn poll_relay(&mut self) {
        let inputs = match self.relay.feed.as_mut() {
            Some(feed) => feed.poll(),
            None => return,
        };
        for input in inputs {
            self.handle_relay_input(input);
        }
        self.sync_subscriptions();
        self.renew_expiring_subscriptions();
    }

    fn handle_relay_input(&mut self, input: RelayInput) {
        match input {
            RelayInput::Ready { hook_url } => {
                let hook_changed = self.relay.hook_url.as_deref() != Some(hook_url.as_str());
                self.relay.hook_url = Some(hook_url);
                self.relay.connected = true;
                self.relay.reconnecting = None;
                if hook_changed {
                    // Existing Graph subscriptions point to an older hook URL; clean them up and recreate.
                    self.shutdown_subscriptions();
                    self.relay.refused.clear();
                    self.relay.chats_all_refused = false;
                }
                self.ensure_ephemeral_key();
            }
            RelayInput::Reconnecting { reason } => {
                self.relay.connected = false;
                self.relay.reconnecting = Some(reason);
                // Immediately catch up via polling while reconnecting.
                self.trigger_resync_check();
            }
            RelayInput::Disconnected => {
                self.relay.connected = false;
                self.relay.reconnecting = None;
            }
            RelayInput::Resync { .. } => {
                self.trigger_resync_check();
            }
            RelayInput::Notification { payload } => {
                self.on_relay_notification(&payload);
            }
        }
    }

    fn ensure_ephemeral_key(&mut self) {
        if self.relay.key.is_some() || self.relay.key_failed {
            return;
        }
        let now = self.clock.now();
        match EphemeralKey::generate_from_seed(self.relay.crypto_seed, now) {
            Ok(key) => self.relay.key = Some(key),
            Err(err) => {
                self.relay.key_failed = true;
                self.out.push(ProviderEvent::Failed {
                    request: "relay".into(),
                    client_ref: None,
                    error: format!("couldn't generate relay encryption key ({err}); continuing with periodic checks"),
                });
            }
        }
    }

    fn sync_subscriptions(&mut self) {
        if !self.relay.connected || self.tokens.is_none() || self.build.is_some() || self.me.is_none() {
            return;
        }
        self.ensure_ephemeral_key();
        if self.relay.key.is_none() || self.relay.hook_url.is_none() {
            return;
        }

        // 1. Presence subscription (1 delegated subscription covering up to 650 watched people).
        self.sync_presence_subscription();

        // 2. Chat messages: probe `/users/{me}/chats/getAllMessages`, fallback to top active chats.
        if !self.relay.chats_all_refused {
            self.ensure_subscription(SubTarget::ChatsAll);
        } else {
            let chat_targets = self.desired_chat_targets();
            for conv in chat_targets {
                self.ensure_subscription(SubTarget::Chat(conv));
            }
        }

        // 3. Channel messages for open and loaded channels (within quota cap).
        for conv in self.desired_channel_targets() {
            self.ensure_subscription(SubTarget::Channel(conv));
        }
    }

    fn sync_presence_subscription(&mut self) {
        if self.watched.is_empty() || self.relay.refused.contains(&SubTarget::Presence) {
            return;
        }
        let mut desired: Vec<String> = self.watched.iter().take(PRESENCE_BATCH).cloned().collect();
        desired.sort();
        desired.dedup();
        if desired.is_empty() {
            return;
        }
        // If watched set expanded beyond what the active presence subscription covers, replace it.
        if let Some(existing_id) = self.relay.by_target.get(&SubTarget::Presence).cloned() {
            let covered_all = desired.iter().all(|id| self.relay.presence_covered.binary_search(id).is_ok());
            if covered_all {
                return;
            }
            self.remove_subscription(&existing_id);
        }
        self.relay.presence_covered = desired;
        self.ensure_subscription(SubTarget::Presence);
    }

    fn desired_chat_targets(&self) -> Vec<ConversationId> {
        let mut out = Vec::new();
        if let Some(open) = &self.live.open
            && !open.as_str().contains('/')
        {
            out.push(open.clone());
        }
        for conv in self.targets.keys() {
            if out.len() >= MAX_CHAT_SUBS {
                break;
            }
            if !conv.as_str().contains('/') && !out.contains(conv) {
                out.push(conv.clone());
            }
        }
        out
    }

    fn desired_channel_targets(&self) -> Vec<ConversationId> {
        let mut out = Vec::new();
        if let Some(open) = &self.live.open
            && open.as_str().contains('/')
        {
            out.push(open.clone());
        }
        for conv in &self.live.channels {
            if out.len() >= MAX_CHANNEL_SUBS {
                break;
            }
            if !out.contains(conv) {
                out.push(conv.clone());
            }
        }
        out
    }

    fn ensure_subscription(&mut self, target: SubTarget) {
        if self.relay.by_target.contains_key(&target) || self.relay.pending.contains(&target) || self.relay.refused.contains(&target) {
            return;
        }
        let Some(resource) = self.resource_path_for(&target) else { return };
        let Some(hook_url) = self.relay.hook_url.clone() else { return };
        let Some((cert_b64, cert_id)) = self.relay.key.as_ref().map(|k| (k.certificate_base64().to_string(), k.certificate_id().to_string())) else {
            return;
        };

        let change_type = match target {
            SubTarget::Presence => "updated",
            SubTarget::ChatsAll | SubTarget::Chat(_) | SubTarget::Channel(_) => "created,updated,deleted",
        };
        let expires_at = self.clock.now() + Duration::minutes(SUBSCRIPTION_TTL_MINUTES);
        let client_state = self.relay.next_client_state();
        let body = json!({
            "changeType": change_type,
            "notificationUrl": hook_url,
            "lifecycleNotificationUrl": hook_url,
            "resource": resource,
            "expirationDateTime": expires_at.to_rfc3339_opts(SecondsFormat::Secs, true),
            "clientState": client_state,
            "includeResourceData": true,
            "encryptionCertificate": cert_b64,
            "encryptionCertificateId": cert_id,
        });
        self.relay.pending.insert(target.clone());
        let url = self.url("/subscriptions");
        self.start(Job::Subscribe { target, client_state }, Request::post_json(url, &body));
    }

    fn resource_path_for(&self, target: &SubTarget) -> Option<String> {
        match target {
            SubTarget::Presence => {
                if self.relay.presence_covered.is_empty() {
                    return None;
                }
                let list: Vec<String> = self.relay.presence_covered.iter().map(|id| format!("'{id}'")).collect();
                Some(format!("/communications/presences?$filter=id in ({})", list.join(",")))
            }
            SubTarget::ChatsAll => {
                let me = self.me.as_ref()?;
                Some(format!("/users/{}/chats/getAllMessages", seg(me.as_str())))
            }
            SubTarget::Chat(conv) => {
                let chat_id = match self.targets.get(conv) {
                    Some(Target::Chat(id)) => id.as_str(),
                    None if !conv.as_str().contains('/') => conv.as_str(),
                    _ => return None,
                };
                Some(format!("/chats/{}/messages", seg(chat_id)))
            }
            SubTarget::Channel(conv) => {
                let (team, channel) = match self.targets.get(conv) {
                    Some(Target::Channel { team, channel }) => (team.as_str(), channel.as_str()),
                    None => conv.as_str().split_once('/')?,
                    _ => return None,
                };
                Some(format!("/teams/{}/channels/{}/messages", seg(team), seg(channel)))
            }
        }
    }

    fn renew_expiring_subscriptions(&mut self) {
        if !self.relay.connected || self.tokens.is_none() {
            return;
        }
        let now = self.clock.now();
        let threshold = now + Duration::minutes(RENEW_BEFORE_MINUTES);
        let due: Vec<String> =
            self.relay.active.values().filter(|sub| !sub.renewing && sub.expires_at <= threshold).map(|sub| sub.id.clone()).collect();
        for id in due {
            self.renew_subscription(&id);
        }
    }

    fn renew_subscription(&mut self, id: &str) {
        let Some(sub) = self.relay.active.get_mut(id) else { return };
        if sub.renewing {
            return;
        }
        sub.renewing = true;
        let new_expiry = self.clock.now() + Duration::minutes(SUBSCRIPTION_TTL_MINUTES);
        let body = json!({
            "expirationDateTime": new_expiry.to_rfc3339_opts(SecondsFormat::Secs, true),
        });
        let url = self.url(&format!("/subscriptions/{}", seg(id)));
        self.start(Job::RenewSubscription { id: id.to_string() }, Request::patch_json(url, &body));
    }

    fn remove_subscription(&mut self, id: &str) {
        if let Some(sub) = self.relay.active.remove(id) {
            self.relay.by_target.remove(&sub.target);
        }
        let url = self.url(&format!("/subscriptions/{}", seg(id)));
        self.start(Job::DeleteSubscription, Request::delete(url));
    }

    pub(super) fn on_subscription_created(&mut self, target: SubTarget, client_state: String, sub: wire::Subscription) {
        self.relay.pending.remove(&target);
        let expires_at = sub.expiration_date_time.unwrap_or_else(|| self.clock.now() + Duration::minutes(SUBSCRIPTION_TTL_MINUTES));
        self.relay.by_target.insert(target.clone(), sub.id.clone());
        self.relay.active.insert(sub.id.clone(), ActiveSub { id: sub.id, target, client_state, expires_at, renewing: false });
    }

    pub(super) fn on_subscription_renewed(&mut self, id: &str, sub: wire::Subscription) {
        if let Some(entry) = self.relay.active.get_mut(id) {
            entry.renewing = false;
            entry.expires_at = sub.expiration_date_time.unwrap_or_else(|| self.clock.now() + Duration::minutes(SUBSCRIPTION_TTL_MINUTES));
        }
    }

    pub(super) fn on_subscription_failed(&mut self, target: SubTarget) {
        self.relay.pending.remove(&target);
        if target == SubTarget::ChatsAll {
            self.relay.chats_all_refused = true;
            // Immediately try per-chat subscriptions for active chats on next sync.
            self.sync_subscriptions();
        } else {
            self.relay.refused.insert(target);
        }
    }

    pub(super) fn on_subscription_renew_failed(&mut self, id: &str) {
        if let Some(sub) = self.relay.active.remove(id) {
            self.relay.by_target.remove(&sub.target);
        }
        // Recreate on next sync and run a catch-up check in case anything was missed.
        self.trigger_resync_check();
    }

    fn on_relay_notification(&mut self, payload: &str) {
        let Ok(envelope) = serde_json::from_str::<GraphNotificationEnvelope>(payload) else {
            return;
        };
        for item in envelope.value {
            self.process_notification(item);
        }
    }

    fn process_notification(&mut self, item: GraphNotification) {
        let Some(sub) = self.relay.active.get(&item.subscription_id).cloned() else {
            return;
        };
        // Constant-time verification of clientState before trusting any notification field.
        let Some(given_state) = item.client_state.as_deref() else {
            return;
        };
        if !bool::from(given_state.as_bytes().ct_eq(sub.client_state.as_bytes())) {
            return;
        }

        if let Some(lifecycle) = item.lifecycle_event.as_deref() {
            self.handle_lifecycle_event(&sub, lifecycle);
            return;
        }

        match sub.target {
            SubTarget::Presence => self.handle_presence_notification(&item),
            SubTarget::ChatsAll | SubTarget::Chat(_) | SubTarget::Channel(_) => {
                self.handle_message_notification(&sub.target, &item);
            }
        }
    }

    fn handle_lifecycle_event(&mut self, sub: &ActiveSub, event: &str) {
        match event {
            "reauthorizationRequired" => self.renew_subscription(&sub.id),
            "missed" => self.trigger_resync_check(),
            "subscriptionRemoved" => {
                self.relay.active.remove(&sub.id);
                self.relay.by_target.remove(&sub.target);
                self.trigger_resync_check();
            }
            _ => {}
        }
    }

    fn handle_presence_notification(&mut self, item: &GraphNotification) {
        if let Some(enc) = item.encrypted_content.as_ref()
            && let Some(key) = self.relay.key.as_ref()
            && let Ok(bytes) = key.decrypt(enc)
            && let Ok(presence) = serde_json::from_slice::<wire::Presence>(&bytes)
        {
            self.on_presence(wire::Page { value: vec![presence], next_link: None });
            return;
        }
        // Fallback when rich content is absent or unreadable: trigger immediate presence check.
        self.presence_at = None;
    }

    fn handle_message_notification(&mut self, target: &SubTarget, item: &GraphNotification) {
        if let Some(enc) = item.encrypted_content.as_ref()
            && let Some(key) = self.relay.key.as_ref()
            && let Ok(bytes) = key.decrypt(enc)
            && let Ok(msg_wire) = serde_json::from_slice::<wire::ChatMessage>(&bytes)
        {
            let Some(conv) = resolve_message_conversation(target, &msg_wire, item.resource.as_deref()) else {
                self.trigger_resync_check();
                return;
            };
            self.ingest_pushed_message(&conv, &msg_wire, item.change_type.as_deref());
            return;
        }
        // Fallback when rich data is omitted (e.g. certain delete events): fetch conversation changes.
        if let Some(conv) = resolve_fallback_conversation(target, item.resource.as_deref()) {
            self.check(&conv);
        } else {
            self.trigger_resync_check();
        }
    }

    fn ingest_pushed_message(&mut self, conversation: &ConversationId, w: &wire::ChatMessage, change_type: Option<&str>) {
        let root = w.reply_to_id.as_deref();
        let Some((mut message, people)) = map::message(conversation, w, root) else {
            return;
        };
        if change_type.is_some_and(|c| c.eq_ignore_ascii_case("deleted")) {
            message.deleted = true;
            message.body.clear();
        }
        if let Some(at) = w.last_modified_date_time.or(w.created_date_time) {
            let since = self.live.since.entry(conversation.clone()).or_insert(at);
            *since = (*since).max(at);
        }
        self.learn(people);
        let key = (conversation.clone(), message.id.clone());
        match self.cache.get(&key) {
            None if self.sending(conversation) && self.me.as_ref() == Some(&message.author) => {}
            None => {
                if self.live.open.as_ref() == Some(conversation) {
                    self.live.lively_at = Some(self.clock.now());
                }
                self.cache.insert(key, message.clone());
                self.out.push(ProviderEvent::MessagePosted { message, client_ref: None });
            }
            Some(old) if *old != message => {
                self.cache.insert(key, message.clone());
                self.out.push(ProviderEvent::MessageChanged { message });
            }
            Some(_) => {}
        }
    }

    fn trigger_resync_check(&mut self) {
        self.live.open_at = None;
        self.live.chats_at = None;
        self.live.channels_at = None;
        self.presence_at = None;
    }
}

fn resolve_message_conversation(target: &SubTarget, msg: &wire::ChatMessage, resource: Option<&str>) -> Option<ConversationId> {
    if let Some(ch) = msg.channel_identity.as_ref()
        && let (Some(team), Some(channel)) = (ch.team_id.as_deref(), ch.channel_id.as_deref())
    {
        return Some(channel_id(team, channel));
    }
    if let Some(chat_id) = msg.chat_id.as_deref().filter(|s| !s.is_empty()) {
        return Some(ConversationId::new(chat_id));
    }
    resolve_fallback_conversation(target, resource)
}

fn resolve_fallback_conversation(target: &SubTarget, resource: Option<&str>) -> Option<ConversationId> {
    match target {
        SubTarget::Chat(c) | SubTarget::Channel(c) => Some(c.clone()),
        SubTarget::ChatsAll => resource.and_then(parse_conversation_from_resource),
        SubTarget::Presence => None,
    }
}

/// Extract a chat or channel conversation id from a Graph notification `resource` string such as
/// `chats('19:abc')/messages('123')` or `chats/19:abc/messages/123`.
fn parse_conversation_from_resource(resource: &str) -> Option<ConversationId> {
    let trimmed = resource.trim_start_matches('/');
    if let Some(rest) = trimmed.strip_prefix("chats('") {
        let id = rest.split("')").next()?;
        if !id.is_empty() {
            return Some(ConversationId::new(id));
        }
    }
    if let Some(rest) = trimmed.strip_prefix("chats/") {
        let id = rest.split('/').next()?;
        if !id.is_empty() {
            return Some(ConversationId::new(id));
        }
    }
    None
}
