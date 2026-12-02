//! What the person is looking at: selection, focus, drafts, the quick switcher, sidebar sections.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use hallway_model::{ConversationId, MessageId, PersonId};
use serde::{Deserialize, Serialize};

/// The pane keys go to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Focus {
    Sidebar,
    Timeline,
    #[default]
    Composer,
    Thread,
    QuickSwitcher,
    Search,
    Browser,
    /// A picture shown big, over everything.
    Viewer,
    /// A formatted Markdown document preview (`document.open`).
    Document,
    /// The reader in the main pane: unread messages, or threads (`reader.open`).
    Reader,
    /// Choosing an emoji to react with (`react.pick`).
    Picker,
    /// Viewing a person's profile card (`profile.open`).
    Profile,
    /// Viewing a chat's pinned messages (`pinned.open`).
    Pinned,
    /// Setting your own status message and availability (`status.open`).
    Status,
    /// Setting a local display name for a channel (`channel.renameOpen`).
    ChannelRename,
    /// Viewing a channel's description, members and files (`channel.details`).
    ChannelDetails,
    /// Settings modal (`settings.open`).
    Settings,
    /// Welcome / sign-in screen when not signed in to an account.
    SignIn,
}

impl Focus {
    pub const PANES: [Focus; 4] = [Focus::Sidebar, Focus::Timeline, Focus::Composer, Focus::Thread];

    pub fn id(self) -> &'static str {
        match self {
            Focus::Sidebar => "sidebar",
            Focus::Timeline => "timeline",
            Focus::Composer => "composer",
            Focus::Thread => "thread",
            Focus::QuickSwitcher => "quickSwitcher",
            Focus::Search => "search",
            Focus::Browser => "browser",
            Focus::Viewer => "viewer",
            Focus::Document => "document",
            Focus::Reader => "reader",
            Focus::Picker => "picker",
            Focus::Profile => "profile",
            Focus::Pinned => "pinned",
            Focus::Status => "status",
            Focus::ChannelRename => "channelRename",
            Focus::ChannelDetails => "channelDetails",
            Focus::Settings => "settings",
            Focus::SignIn => "signIn",
        }
    }

    pub fn from_id(s: &str) -> Option<Focus> {
        [
            Focus::Sidebar,
            Focus::Timeline,
            Focus::Composer,
            Focus::Thread,
            Focus::QuickSwitcher,
            Focus::Search,
            Focus::Browser,
            Focus::Viewer,
            Focus::Document,
            Focus::Reader,
            Focus::Profile,
            Focus::Pinned,
            Focus::Status,
            Focus::ChannelRename,
            Focus::ChannelDetails,
            Focus::Settings,
            Focus::SignIn,
        ]
        .into_iter()
        .find(|f| f.id() == s)
    }
}

/// What a reader shows: unread messages by conversation, the threads the person is in, or unsent drafts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReaderKind {
    Unreads,
    Threads,
    Drafts,
}

/// The reader open in the main pane, and the block the cursor is on.
#[derive(Clone, Debug)]
pub(crate) struct Reader {
    pub(crate) kind: ReaderKind,
    pub(crate) cursor: usize,
}

/// A section the person made in the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CustomSection {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) members: Vec<ConversationId>,
}

/// Browsing every channel: what was typed and the row under the cursor (an index into the
/// filtered list, which can be long).
#[derive(Clone, Debug, Default)]
pub(crate) struct Browser {
    pub(crate) kind: BrowseKind,
    pub(crate) query: String,
    pub(crate) selected: usize,
}

/// What a browser lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BrowseKind {
    /// Every channel the person can open.
    #[default]
    Channels,
    /// Every chat, newest first: the history the sidebar leaves out.
    Chats,
    /// Channel threads the person is in (started, replied to, mentioned in), newest reply first.
    Threads,
    /// Every meeting's chat, newest first: the meetings the sidebar leaves out.
    Meetings,
}

impl BrowseKind {
    /// Lists chats: newest first, one line each with the last message, going further back.
    pub fn chat_like(self) -> bool {
        matches!(self, Self::Chats | Self::Meetings)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Switcher {
    pub(crate) query: String,
    pub(crate) selected: usize,
    /// People picked for a new (group) chat (`quickSwitch.pick` / `quickSwitch.unpick`).
    pub(crate) picked: Vec<PersonId>,
}

/// The search panel: what was typed, the result under the cursor, and the provider search
/// asked for (by id) and for which query.
#[derive(Clone, Debug, Default)]
pub(crate) struct Search {
    pub(crate) query: String,
    pub(crate) selected: usize,
    /// The query last sent to the provider, and its id.
    pub(crate) ran: Option<(String, u64)>,
    pub(crate) loading: bool,
}

/// Which draft: the conversation's own, or a thread's.
pub(crate) type DraftKey = (ConversationId, Option<MessageId>);

#[derive(Clone, Default)]
pub(crate) struct Ui {
    pub(crate) selected: Option<ConversationId>,
    pub(crate) focus: Focus,
    /// When the saved copy shown at the start was made: the listing catches up from there.
    pub(crate) copied_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The chat asked for (`chat.start`), by its client reference: it opens when it arrives.
    pub(crate) starting: Option<String>,
    /// The last name the directory was asked about (`findPeople`).
    pub(crate) people_asked: String,
    /// What the main pane reads instead of a conversation (`reader.open`).
    pub(crate) reader: Option<Reader>,
    /// A picture shown big (`image.open`), and the focus to go back to.
    pub(crate) viewer: Option<(hallway_model::ImageRef, Focus)>,
    /// A formatted Markdown document shown in the viewer (`document.open`): URL, fallback title, return focus.
    pub(crate) document: Option<(String, String, Focus)>,
    /// A person's profile card (`profile.open`), and the focus to go back to.
    pub(crate) profile: Option<(PersonId, Focus)>,
    /// A chat's pinned messages modal (`pinned.open`): conversation, selected index, return focus.
    pub(crate) pinned: Option<(ConversationId, usize, Focus)>,
    /// The open status modal (`status.open`).
    pub(crate) status_editor: Option<crate::status::StatusEditor>,
    /// Renaming a channel locally (`channel.renameOpen`).
    pub(crate) channel_rename: Option<ChannelRename>,
    /// Channel details modal (`channel.details`): conversation and return focus.
    pub(crate) channel_details: Option<(ConversationId, Focus)>,
    /// Open Settings modal (`settings.open`).
    pub(crate) settings_modal: Option<crate::account::SettingsModal>,
    /// Account / authentication / local-cache state managed by the app shell.
    pub(crate) account: crate::account::AccountState,
    /// Local display name overrides for channels (kept with the account, never changes Teams).
    pub(crate) channel_names: BTreeMap<ConversationId, String>,
    /// User-saved custom status presets (roamed with the account).
    pub(crate) status_presets: Vec<crate::status::StatusPreset>,
    /// Recent custom statuses applied by the person (roamed with the account, newest first).
    pub(crate) recent_statuses: Vec<crate::status::StatusPreset>,
    /// The root of the open thread (channels).
    pub(crate) thread: Option<MessageId>,
    /// The message the timeline cursor is on.
    pub(crate) cursor: Option<MessageId>,
    pub(crate) drafts: HashMap<DraftKey, String>,
    /// Cursor and optional selection range inside each draft.
    pub(crate) draft_cursors: HashMap<DraftKey, crate::composer::DraftSelection>,
    /// Undo/redo stacks per draft.
    pub(crate) draft_history: HashMap<DraftKey, crate::composer::DraftHistory>,
    /// Files and images staged in each draft, sent together with the message on `composer.send`.
    pub(crate) draft_attachments: HashMap<DraftKey, Vec<crate::composer::StagedAttachment>>,
    /// Counter for unique staged attachment ids.
    pub(crate) next_attachment: u64,
    /// User toggled the composer's formatting toolbar hidden (`Aa` button); false by default so
    /// the toolbar expands automatically once the composer is focused.
    pub(crate) toolbar_hidden: bool,
    /// Accepted `@mentions` in each draft, so Backspace can shorten full names to first names
    /// while keeping the mention bound to its person when sent.
    pub(crate) draft_mentions: HashMap<DraftKey, Vec<DraftMention>>,
    /// Accepted `#channel` mentions/links in each draft.
    pub(crate) draft_channel_mentions: HashMap<DraftKey, Vec<DraftChannelMention>>,
    /// The message the next chat message quotes (chats have no threads).
    pub(crate) quoting: Option<MessageId>,
    pub(crate) switcher: Option<Switcher>,
    pub(crate) browser: Option<Browser>,
    pub(crate) search: Option<Search>,
    /// Where the "new" line goes in a conversation: before this message.
    pub(crate) new_marker: Option<(ConversationId, MessageId)>,
    /// Mark this conversation read once its messages arrive.
    pub(crate) read_on_load: Option<ConversationId>,
    pub(crate) sections: Vec<CustomSection>,
    /// Settings kept with the account: asked for, arrived (so saving can't overwrite them with
    /// defaults), and changed since last saved.
    pub(crate) settings_asked: bool,
    pub(crate) settings_loaded: bool,
    pub(crate) settings_dirty: bool,
    pub(crate) starred: Vec<ConversationId>,
    /// Conversations the person added to the sidebar (by opening them), oldest first. Channels
    /// show only when added, starred or in a section of their own; chats also while recent.
    pub(crate) sidebar: Vec<ConversationId>,
    /// Chats the person took out of the sidebar, and when: they come back with a newer message.
    pub(crate) hidden: BTreeMap<ConversationId, chrono::DateTime<chrono::Utc>>,
    /// Chats the person opened (or added), and when: that counts as activity, so an old chat
    /// opened shows with the recent ones and ages out with them. Keeping one is starring it.
    pub(crate) touched: BTreeMap<ConversationId, chrono::DateTime<chrono::Utc>>,
    /// The kept settings couldn't be read (so listing everything doesn't wait for them).
    pub(crate) settings_failed: bool,
    pub(crate) collapsed: BTreeSet<String>,
    /// Conversations muted by the person (roamed with the account: no notifications, not bold).
    pub(crate) muted: BTreeSet<ConversationId>,
    /// One line for the person: what just happened or went wrong.
    pub(crate) notice: Option<String>,
    /// Links the person asked to open, for the front-end to hand to the browser
    /// (`Session::take_opened`).
    pub(crate) opened: Vec<String>,
    /// Strings the person asked to copy to the clipboard (`Session::take_copied`).
    pub(crate) copied: Vec<String>,
    /// Paths the person asked to share (`/upload`), for the host to read.
    pub(crate) file_requests: Vec<String>,
    pub(crate) next_ref: u64,
    /// How the system reads times (zone, clock, dates), what "auto" means.
    pub(crate) system_time: crate::time::Local,
    /// What the person chose over it.
    pub(crate) time: crate::time::TimeChoices,
    /// When the saved copy on screen was made; `None` once the provider has answered.
    pub(crate) saved_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The provider couldn't be reached while the saved copy was on screen.
    pub(crate) saved_offline: bool,
    /// The colour theme the person chose.
    pub(crate) appearance: crate::appearance::Appearance,
    /// Whether the window is in front (`app.window`); hosts without one stay in front.
    pub(crate) window: Window,
    /// When the person last ran a command (pressed, clicked, typed): what "idle" counts from.
    pub(crate) last_input: chrono::DateTime<chrono::Utc>,
    /// Editing a message the person sent, in a message box (`chat.edit`).
    pub(crate) editing: Option<Editing>,
    /// The person's messages whose edit or deletion is on its way.
    pub(crate) changing: HashMap<MessageId, Change>,
    /// Asking whether to delete this message (`chat.delete` without `confirm`).
    pub(crate) confirm_delete: Option<(ConversationId, MessageId)>,
    /// When the person last looked at each thread (by its first message): replies after that are new.
    pub(crate) threads_seen: HashMap<MessageId, chrono::DateTime<chrono::Utc>>,
    /// Since when threads are followed for this account (kept with the account): replies from
    /// before it aren't new, since Microsoft Graph keeps no read state for channels.
    pub(crate) threads_from: Option<chrono::DateTime<chrono::Utc>>,
    /// Choosing an emoji to react to a message with.
    pub(crate) picker: Option<Picker>,
    /// The emoji the person reacted with lately, newest first (kept with the account).
    pub(crate) recent_emoji: Vec<String>,
    /// The skin tone emoji that come in tones are shown and sent in: 0 is their own yellow, 1 to 5
    /// lightest to darkest (kept with the account).
    pub(crate) skin_tone: u8,
    /// Emoticons typed in a message box stay as typed (kept with the account; off by default).
    pub(crate) emoticons_off: bool,
    /// When true, external (non-Microsoft) web links are not fetched for OpenGraph previews.
    /// Off by default (external previews are enabled on desktop and terminal).
    pub(crate) external_previews_off: bool,
    /// When true, channel names stay as Microsoft Teams reports them instead of collapsing to
    /// lowercase `#slug-names`. Off by default (slugified channel names are enabled by default).
    pub(crate) channel_slugs_off: bool,
    /// What typing just turned into an emoji, so Backspace right after puts the text back.
    pub(crate) converted: Option<Converted>,
    /// The emoji suggestion under the cursor while a `:name` is typed.
    pub(crate) suggestion: usize,
    /// The draft the suggestions were dismissed for (Esc); they come back once it changes.
    pub(crate) suggestions_dismissed: Option<String>,
    /// A conversation the person marked unread while it is open: it stays unread (new messages
    /// don't mark it read) until they open it again or mark it read.
    pub(crate) kept_unread: Option<ConversationId>,
    /// What notifies, and the notifications waiting for the front-end.
    pub(crate) notify: crate::notify::NotifyPrefs,
    pub(crate) outbox: crate::notify::Outbox,
    /// Calls and meetings preferences, active calls, pending UPN resolution, and calm floating alerts.
    pub(crate) calls: crate::calls::CallState,
}

/// Text typing turned into an emoji or live Markdown: in which box, the draft and cursor before
/// and after, so Backspace right after puts back what was typed.
#[derive(Clone, Debug)]
pub(crate) struct Converted {
    pub(crate) key: DraftKey,
    pub(crate) before: String,
    pub(crate) before_cursor: usize,
    pub(crate) after: String,
    pub(crate) after_cursor: usize,
}

/// Where a chosen emoji in the picker goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PickerTarget {
    React { conversation: ConversationId, message: MessageId },
    Status,
    Composer,
}

/// The emoji picker: what it picks for, what is typed, the emoji under the cursor, and
/// where the keyboard goes back to.
#[derive(Clone, Debug)]
pub(crate) struct Picker {
    pub(crate) target: PickerTarget,
    pub(crate) query: String,
    pub(crate) selected: usize,
    pub(crate) back: Focus,
}

/// The local channel rename dialog: which channel, the typed name, and where focus returns.
#[derive(Clone, Debug)]
pub(crate) struct ChannelRename {
    pub(crate) conversation: ConversationId,
    pub(crate) text: String,
    pub(crate) back: Focus,
}

/// An accepted `@mention` inside a composer draft: where `@…` lives in the draft string, and who
/// it refers to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DraftMention {
    pub(crate) start: usize,
    pub(crate) len: usize,
    pub(crate) person: PersonId,
    pub(crate) full_name: String,
}

/// An accepted `#channel` reference inside a composer draft.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DraftChannelMention {
    pub(crate) start: usize,
    pub(crate) len: usize,
    pub(crate) conversation: ConversationId,
}

/// A message being edited: the box it is edited in, and what that box held before.
#[derive(Clone, Debug)]
pub(crate) struct Editing {
    pub(crate) key: DraftKey,
    pub(crate) message: MessageId,
    pub(crate) stashed: String,
    pub(crate) stashed_mentions: Vec<DraftMention>,
    pub(crate) stashed_channel_mentions: Vec<DraftChannelMention>,
}

/// An edit (its new text) or a deletion (`None`) on its way, and the box it came from.
#[derive(Clone, Debug)]
pub(crate) struct Change {
    pub(crate) key: DraftKey,
    pub(crate) text: Option<String>,
}

/// The app's window as the front-end reports it. The default is a window in front.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Window {
    /// Another window has the keyboard.
    pub(crate) unfocused: bool,
    /// Minimised or hidden.
    pub(crate) hidden: bool,
}

impl Window {
    /// The person can see the window and is using it: messages arriving in the open
    /// conversation are read as they arrive.
    pub(crate) fn in_front(self) -> bool {
        !self.unfocused && !self.hidden
    }
}

impl Ui {
    pub(crate) fn draft_key(&self) -> Option<DraftKey> {
        let conv = self.selected.clone()?;
        let thread = if self.focus == Focus::Thread { self.thread.clone() } else { None };
        Some((conv, thread))
    }
}
