# Daily workflow gaps

The gaps a person notices using this app all day, ranked by how often they get in the way. Each
says what is missing here, whether Microsoft Graph allows it (else it belongs to a provider
plug-in, docs/provider-protocol.md), and roughly how big it is. Everything here is described in our
own words, as standards/clean-room.md asks.

Done items move to ROADMAP.md. Graph limits that can't be closed in the core are at the end.

## 1. Starting a conversation with anyone

- ~~**A new direct message from search.**~~ Done: typing a name in the quick switcher or the
  chat history also searches the directory; someone without a chat shows under People as
  "Start a chat", which opens it (`chat.start`).
- **A new group chat** from a few names. `chat.start` takes several people already; what's
  missing is picking more than one in the search box. Small.

## 2. Acting on a message

- **Message buttons on hover in the terminal**: the terminal shows them on the selected
  message (a click selects one); following the mouse there needs motion events. Small.
- ~~**Copy a link to a message.**~~ Done: `chat.copyLink` (`L` or the message's "Copy link"
  button) copies Graph's `webUrl` or a Teams channel message deep link to the clipboard
  (egui clipboard on desktop, OSC 52 in the terminal).
- ~~**Remind me about this message.**~~ Done: `chat.remind` (or the message's "Remind me"
  button) creates a To Do task linking back to the message.

## 3. People

- ~~**A profile card**~~ Done: clicking a message author's name (or running `profile.open`)
  shows photo/initials, availability and status, job title, department, office, email
  (from Graph `/users/{id}`), and a "Message" button.

## 4. Reading

- ~~**Scrolled up, new messages don't move the view**~~ Done: the terminal keeps the viewport
  anchored when new messages arrive while scrolled up, and both apps show a clickable
  "new messages below" jump control.
- ~~**Drafts in the sidebar**~~ Done: conversations with unsent drafts show a draft badge in
  the sidebar, and a "Drafts" shortcut opens the Drafts reader (`reader.open` with
  `kind: "drafts"`) to jump to or discard unsent drafts.
- ~~**Pinned messages**~~ Done: chats load `/chats/{id}/pinnedMessages?$expand=message`,
  show a "Pinned (N)" button in the header, and open a pinned-messages list (`pinned.open`)
  that jumps straight to any pinned message.
- ~~**Full date on hover**~~ Done: hovering a message timestamp on the desktop shows the full
  date and time in the person's zone and locale (`MessageRow.full_time`).
- **Links in the terminal through its own hyperlinks** (OSC 8), so a terminal's own link
  handling (hover, copy address) works too; today a click on a link or `o` opens it. Small.
- **Links read out as links** by screen readers on the desktop (today the message's text is
  read, the link's words with it). Small.
## 5. Conversations

- ~~**Hide a chat from the list**~~ Done: `chat.hide` calls Graph `POST /chats/{id}/hideForUser`
  and takes the chat out of the sidebar.
- ~~**Mute a conversation**~~ Done: `sidebar.mute` mutes or unmutes any conversation (roamed
  with the account: no notifications, dimmed in the sidebar, excluded from unread counts).
- **Channel details**: members, description, files. Graph: channel members, `filesFolder`.
  Medium.
- **Meetings from the calendar.** The meetings history lists meeting chats, going back as far
  as the chats are listed; a meeting whose chat hasn't been listed yet (or never had a message)
  isn't there. The calendar (`/me/calendarView`, with each event's online meeting and so its
  chat) would fill it in, but needs `Calendars.Read`, which the app doesn't ask for yet: a new
  permission means everyone signs in again, and an administrator may have to consent. Medium.
- **External web link previews** (done on desktop and terminal): non-Microsoft `https://` links
  fetch OpenGraph / `<title>` metadata and `og:image` thumbnails through an unauthenticated,
  SSRF-guarded worker pool in `crates/net` (no Microsoft tokens leave Microsoft hosts; enabled by
  default, turned off with `previews.external` or `[previews] external = false` in `config.toml`).
  The web build stays Microsoft-only because of browser CORS.

## 5b. Done since the list was written

- A shared document (PDF, Word, PowerPoint, Excel, OpenDocument, RTF, CSV, HTML) shows a picture
  of its first page on its card and its file size, from Graph's `driveItem` metadata and
  thumbnails; a click shows the preview big, its name (or `o`) opens the file. Pasted
  SharePoint/OneDrive/Loop links and Teams message deep links in message bodies resolve into
  inline preview cards through Microsoft Graph, staying inside Microsoft's hosts. One Graph can't
  render is left out quietly. The terminal draws previews paired with their file lines where it
  can draw pictures.
- Unreads and Threads as readers in the main pane, marked read there; message avatars beside
  the name and first lines (two rows in the terminal, 36 points on the desktop); larger text and
  rows in the desktop's sidebar.
- In the readers, Esc only closes (R marks read); a thread's heading names its channel once and
  who is in it; replies from before threads were followed aren't new, and threads looked at stay
  seen on every device (kept with the account). Photos and pictures have rounded corners in the
  terminal too; the sidebar's `#` sits against the name.
- Links read as links: their text alone, underlined in the link colour, opening on a click (the
  whole address on hover on the desktop); a long bare address shortened to its site and path.
  Graph's links keep their text both ways (`<https://…|text>` in the shared markup).
- Earlier meetings: "All meetings" (`Ctrl+Shift+M`) lists every meeting's chat, newest first,
  searchable by its name or who was in it, looking further back past the end.
- Acting on a message: buttons on it (add a reaction, reply, edit, mark unread, delete) on hover
  on the desktop and on the selected message in both apps; an emoji picker (`+`), recent ones
  first and kept with the account, found by typing; mark unread from a message (`u`), in Teams
  too for chats, staying unread while open.
- Emoji: every Unicode emoji, in colour on the desktop (Noto Color Emoji), in the picker by group
  and found by its shared `:name:`. Typing `:name:` turns into the emoji at the closing colon,
  with suggestions after `:` and two letters (Tab or Enter takes one, Esc hides them);
  emoticons such as `:)` and `<3` turn at the space after them (`composer.emoticons` turns
  that off, kept with the account); never in code or links; Backspace right after puts the text
  back. Names in text sent whole (pasted, `chat.send`) turn too. What is sent is the Unicode
  emoji, so the official clients show their own.
- Skin tones: one tone for hands and people (the picker's row, `Ctrl+T`, `emoji.skinTone`), kept
  with the account, in the picker, suggestions and `:names:`; `:skin-tone-2:` to `:skin-tone-6:`
  after an emoji. Reactions with the organisation's own emoji show by name and picture instead of
  being dropped; Graph can't add them.

## 6. The terminal and the desktop alike

- **Hover highlight** on rows in the terminal (the desktop has it). Small.
- **A "Jump to…" button** above the terminal's sidebar, as on the desktop. Small.
- **The desktop picture viewer and grouped search** were built alongside the terminal's and are
  checked by tests, but not yet looked at on screen. Review.

## Can't be closed in the core

- **Reaction skin tones from Teams**: checked against Graph (`hallway-cli shape` on both
  `v1.0` and `--beta`): `chatMessageReaction` returns an untoned 1-character `reactionType` (e.g.
  `👍` with `displayName: "like"`) and no skin-tone field, so Teams' multi-tone reactions can't be
  recovered through Graph alone (belongs to a provider plug-in). When distinct skin tones *are*
  present (via `setReaction` or a plug-in), they group into one multi-tone pill (`👍👍🏻👍🏽 3`).
- **Typing indicators, read receipts, the activity feed, saved items, calls**: Graph doesn't
  offer them; a provider plug-in can.
- **Instant updates**: the apps check on a timer until the relay (ROADMAP phase 4) exists.
- **Unread counts for channels**: Graph keeps no read state for channels; a channel's count is
  known once opened, and its marker stays on this computer.
- **Link previews**: fetching arbitrary pages would leave Microsoft's hosts, which the core
  doesn't do.
- **Old group chats by name**: chats are listed back a month (from the saved copy on, after the
  first start); an older group chat found by its name needs "look further back" in the chat
  history. People are found at once (their chat comes with `startChat`), and message search
  finds a chat by what was said.
