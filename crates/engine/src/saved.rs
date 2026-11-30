//! A saved copy of the account: what the sidebar and the conversations showed, so the app opens at
//! once and still shows them without a network. The engine only makes and reads the copy (data);
//! the app keeps it on disk.
//!
//! The copy is shown until the provider's own answer arrives, which replaces it; the view says so
//! (`View::saved`) the whole time.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use base64::Engine as _;
use hallway_model::{Conversation, ConversationId, ImageId, LinkPreview, Message, MessageId, Person, PersonId, Team};

use crate::Session;
use crate::data::{PAGE, Pic, PreviewState};

/// Most photos kept in a copy.
const MAX_PHOTOS: usize = 400;
/// Most pictures of messages kept with a copy, and their most bytes together (as they came).
const MAX_PICTURES: usize = 300;
const MAX_PICTURE_BYTES: usize = 96 << 20;
/// Most resolved link previews kept in a copy.
const MAX_PREVIEWS: usize = 200;

/// A person's photo as it came, in base64, or `None` for someone with no photo, so the copy
/// shows them at once; both are asked for again in the background.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPhoto {
    pub id: ImageId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
}

/// The copy's format. A copy of another version is not read (it is made again).
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedCopy {
    pub version: u32,
    pub saved: DateTime<Utc>,
    /// The provider it came from; a copy is only read by the same one.
    pub provider: String,
    pub me: PersonId,
    pub people: Vec<Person>,
    pub teams: Vec<Team>,
    pub conversations: Vec<Conversation>,
    /// The newest messages of each conversation that had loaded, oldest first.
    pub messages: Vec<Message>,
    pub selected: Option<ConversationId>,
    /// Unsent drafts: conversation, thread root, text.
    pub drafts: Vec<(ConversationId, Option<MessageId>, String)>,
    /// The sidebar as the person arranged it (the settings kept with the account), so it shows
    /// the same before those arrive, or offline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar: Option<serde_json::Value>,
    /// People's photos, so faces show before they are fetched again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub photos: Vec<SavedPhoto>,
    /// The pictures in the kept messages that had come, newest first. The app keeps their bytes
    /// beside the copy (`Session::picture_bytes`) and gives them back after restoring it
    /// (`Session::restore_pictures`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<ImageId>,
    /// Resolved link previews for URLs in the kept messages, so cards show at once on reopen
    /// without shifting the timeline when the network answers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub previews: Vec<LinkPreview>,
}

/// The newest `page` non-deleted messages of `c`, oldest first. For channels, keeps the newest
/// `page` root posts plus all of their replies so reopening a channel does not lose older roots
/// to busy threads.
fn kept_messages(c: &Conversation, all: &[Message], page: usize) -> Vec<Message> {
    if !c.is_channel() {
        let mut kept: Vec<Message> = all.iter().filter(|m| !m.deleted).rev().take(page).cloned().collect();
        kept.reverse();
        return kept;
    }
    let roots: std::collections::HashSet<MessageId> =
        all.iter().filter(|m| !m.deleted && m.reply_to.is_none()).rev().take(page).map(|m| m.id.clone()).collect();
    all.iter().filter(|m| !m.deleted && (roots.contains(&m.id) || m.reply_to.as_ref().is_some_and(|r| roots.contains(r)))).cloned().collect()
}

/// Ready link previews referenced by `messages`, newest messages first, up to [`MAX_PREVIEWS`].
fn kept_previews(data: &crate::data::Data, messages: &[Message]) -> Vec<LinkPreview> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for m in messages.iter().rev() {
        let urls = m
            .attachments
            .iter()
            .filter_map(|a| match a {
                hallway_model::Attachment::File { url, .. } => Some(url.clone()),
                hallway_model::Attachment::Card { .. } => None,
            })
            .chain(crate::markup::links(&m.body));
        for url in urls {
            if out.len() >= MAX_PREVIEWS {
                return out;
            }
            if !seen.insert(url.clone()) {
                continue;
            }
            if let Some(PreviewState::Ready(preview)) = data.previews.get(&url) {
                out.push((**preview).clone());
            }
        }
    }
    out
}

impl Session {
    /// A copy of the account as it is now; `None` before the provider has said whose it is.
    pub fn saved_copy(&self) -> Option<SavedCopy> {
        let data = &self.state.data;
        let me = data.me.clone()?;
        let provider = data.provider.as_ref()?.id.clone();
        let page = usize::try_from(PAGE).unwrap_or(50);
        let conversations: Vec<Conversation> = data.conversations.iter().filter(|c| !data.transient.contains(&c.id)).cloned().collect();
        let messages: Vec<Message> = conversations
            .iter()
            // Loaded this time, or kept from the last copy and not opened since.
            .filter(|c| data.loaded.contains(&c.id) || !data.messages(&c.id).is_empty())
            .flat_map(|c| kept_messages(c, data.messages(&c.id), page))
            .collect();
        let previews = kept_previews(data, &messages);
        let drafts = self
            .state
            .ui
            .drafts
            .iter()
            .map(|(key, text)| {
                // A box being edited holds the message's words; what it held before is the draft.
                let editing = self.state.ui.editing.as_ref().filter(|e| &e.key == key);
                (key, editing.map_or(text, |e| &e.stashed))
            })
            .filter(|(_, text)| !text.trim().is_empty())
            .map(|((c, t), text)| (c.clone(), t.clone(), text.clone()))
            .collect();
        Some(
            SavedCopy {
                version: VERSION,
                saved: self.clock.now(),
                provider,
                me,
                people: data.people.values().cloned().collect(),
                teams: data.teams.values().cloned().collect(),
                conversations,
                messages,
                selected: self.state.ui.selected.clone().filter(|s| !data.transient.contains(s)),
                drafts,
                sidebar: Some(crate::settings::to_json(&self.state.ui)),
                photos: self.saved_photos(),
                pictures: Vec::new(),
                previews,
            }
            .with_pictures(self),
        )
    }

    /// A picture's bytes as they came, while kept in memory.
    pub fn picture_bytes(&self, id: &ImageId) -> Option<Arc<Vec<u8>>> {
        self.state.data.encoded.get(id).cloned()
    }

    /// Give back pictures kept with the copy: their compressed bytes stay ready so each
    /// conversation decodes its own pictures locally when opened without hitting the network or
    /// overflowing decoded RAM on startup. Pictures of the currently open conversation decode now.
    pub fn restore_pictures(&mut self, pictures: Vec<(ImageId, Vec<u8>)>) {
        let data = &mut self.state.data;
        for (id, bytes) in pictures {
            data.encoded.insert(id, Arc::new(bytes));
        }
        crate::data::decode_cached_visible(&mut self.state);
        self.revision += 1;
    }

    /// The photos to keep: each person's that came, and who has none.
    fn saved_photos(&self) -> Vec<SavedPhoto> {
        let data = &self.state.data;
        let mut ids: Vec<&ImageId> = data.people.values().filter_map(|p| p.photo.as_ref()).collect();
        ids.sort();
        ids.dedup();
        ids.into_iter()
            .filter_map(|id| match (data.images.get(id), data.encoded.get(id)) {
                (Some(Pic::Ready(_)), Some(bytes)) => {
                    Some(SavedPhoto { id: id.clone(), data: Some(base64::engine::general_purpose::STANDARD.encode(bytes.as_slice())) })
                }
                (Some(Pic::Failed(_)), _) => Some(SavedPhoto { id: id.clone(), data: None }),
                _ => None,
            })
            .take(MAX_PHOTOS)
            .collect()
    }

    /// Show `copy` until the provider answers. Refused (`false`) when the provider has already
    /// answered, or the copy is another provider's or another version's.
    pub fn restore(&mut self, copy: SavedCopy) -> bool {
        let provider = self.state.data.provider.as_ref().map(|p| p.id.as_str());
        if copy.version != VERSION || self.state.data.me.is_some() || provider.is_some_and(|p| p != copy.provider) {
            return false;
        }
        let data = &mut self.state.data;
        data.me = Some(copy.me);
        data.people = copy.people.into_iter().map(|p| (p.id.clone(), p)).collect();
        data.teams = copy.teams.into_iter().map(|t| (t.id.clone(), t)).collect();
        // Drop any stale placeholder chats written by older builds (synthetic `mail:` members).
        let mut stale_placeholders = std::collections::HashSet::new();
        let clean_conversations: Vec<Conversation> = copy
            .conversations
            .into_iter()
            .filter(|c| {
                let bogus = c.members.iter().any(|m| m.as_str().starts_with("mail:"));
                if bogus {
                    stale_placeholders.insert(c.id.clone());
                }
                !bogus
            })
            .collect();
        data.set_conversations(clean_conversations);
        for m in copy.messages {
            if !stale_placeholders.contains(&m.conversation) {
                data.insert(m);
            }
        }
        for preview in copy.previews {
            data.previews.insert(preview.url.clone(), PreviewState::Ready(Box::new(preview)));
        }
        let ui = &mut self.state.ui;
        if let Some(v) = &copy.sidebar {
            crate::settings::apply(ui, v);
        }
        if !stale_placeholders.is_empty() {
            ui.sidebar.retain(|id| !stale_placeholders.contains(id));
            ui.touched.retain(|id, _| !stale_placeholders.contains(id));
        }
        ui.selected = copy.selected.filter(|s| data.conversation(s).is_some());
        for (c, t, text) in copy.drafts {
            ui.drafts.entry((c, t)).or_insert(text);
        }
        ui.saved_at = Some(copy.saved);
        ui.copied_at = Some(copy.saved);
        for photo in copy.photos {
            let decoded = photo.data.as_deref().map(|d| base64::engine::general_purpose::STANDARD.decode(d));
            let pic = match decoded {
                Some(Ok(bytes)) => match crate::images::decode(&bytes) {
                    Ok(p) => {
                        data.encoded.insert(photo.id.clone(), Arc::new(bytes));
                        Pic::Ready(Arc::new(p))
                    }
                    Err(_) => continue,
                },
                Some(Err(_)) => continue,
                None => Pic::Failed("no photo".into()),
            };
            data.images.insert(photo.id.clone(), pic);
            data.stale.insert(photo.id);
        }
        self.revision += 1;
        true
    }
}

impl SavedCopy {
    /// The pictures of the kept messages, link previews and custom reactions that came, newest
    /// first, within the limits.
    fn with_pictures(mut self, session: &Session) -> Self {
        let mut total = 0usize;
        let mut seen = std::collections::HashSet::new();
        let mut add = |id: &ImageId| {
            if self.pictures.len() >= MAX_PICTURES || !seen.insert(id.clone()) {
                return;
            }
            let Some(bytes) = session.picture_bytes(id) else { return };
            if total + bytes.len() > MAX_PICTURE_BYTES {
                return;
            }
            total += bytes.len();
            self.pictures.push(id.clone());
        };
        for m in self.messages.iter().rev() {
            for i in &m.images {
                add(&i.id);
            }
            for r in &m.reactions {
                if let Some(id) = &r.image {
                    add(id);
                }
            }
        }
        for p in &self.previews {
            if let Some(i) = &p.image {
                add(&i.id);
            }
        }
        self
    }
}
