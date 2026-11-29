# Hallway

**Skip the maze. A fast, structured Rust client for Microsoft Teams.**

Hallway brings keyboard-first, sidebar-and-threads order to Microsoft Teams through Microsoft Graph,
so colleagues on the official clients see ordinary Teams messages. Pure Rust, with a desktop app
(egui), a terminal app and a web build (the desktop's front-end in the browser, docs/web.md) that
draw the same view.

**Agent-friendly by default.** Every action is a registered command. Everything on screen is
inspectable as JSON. The running app has an authenticated control channel, and the CLI can serve
MCP either headless or bridged to the running app.

> Status: phases 1 to 3 of ROADMAP.md. It works with a real account through Microsoft Graph
> (chats, channels, threads, reactions, pictures, files, search, presence and status, reminders,
> meetings), and offline on synthetic personas for development and tests. New messages are
> checked for, every few seconds in the conversation you have open and every minute or two
> elsewhere, until live updates through a relay (phase 4). The apps keep a saved copy of the account
> so they open at once and work offline (docs/graph.md, "The saved copy"). Signing in needs no setup: the app
> has its own registration (docs/graph.md, including what an administrator has to consent to).

## Try it

With synthetic personas, no account needed:

```sh
cargo run -p hallway-desktop -- --scenario busy-org            # the desktop app (--dark for dark colours)
cargo run -p hallway-tui-app -- --scenario busy-org            # the terminal app
cargo run -p hallway-tui-app -- --scenario busy-org --control  # …with the control channel (port 7990)
cargo run -p hallway-cli -- send 7990 ui.render                # what it shows, as text
cargo run -p hallway-cli -- run --scenario busy-org --cmd nav.nextUnread
cargo run -p hallway-cli -- metrics                            # actions per task vs budgets
cargo run -p hallway-cli -- shots && cargo run -p hallway-cli -- gallery
```

With your work or school account (docs/graph.md says what your administrator may have to consent to):

```sh
cargo run -p hallway-cli -- login           # opens your browser; --device-code for a code instead
cargo run -p hallway-desktop -- --graph
cargo run -p hallway-tui-app -- --graph     # --images kitty|sixel|blocks|off to choose how pictures show
```

Slash commands in any message box: `/status`, `/away`, `/busy`, `/dnd`, `/offline`, `/active`,
`/search`, `/open`, `/remind me to … in 20m|at 15:30|tomorrow`, `/upload path`, `/shrug`, `/me`,
`/meet`, `/help`; `//` sends text that starts with `/`.

Emoji: type `:name:` (`:thumbsup:`, `:tada:`, the names many chat apps share) and it becomes the
emoji when you type the closing colon; after `:` and two letters, matching emoji are suggested
(Tab or Enter takes one, ↑/↓ choose, Esc hides them). Emoticons such as `:)`, `:D` and `<3` become
emoji at the space after them; `composer.emoticons` `{"on": false}` keeps them as typed. Nothing
changes inside code or links, and Backspace right after puts back what you typed. Colleagues on the
official clients see ordinary emoji. A skin tone chosen in the picker (or `Ctrl+T` there, or
`emoji.skinTone`) applies to hands and people everywhere, kept with your account; `:wave::skin-tone-4:`
picks one for a single emoji. Reactions with your organisation's own emoji show by name and picture;
Microsoft Graph accepts only standard emoji, so those can't be added from here.

**Unreads** and **Threads** lead the sidebar (`Ctrl+Shift+A`, `Ctrl+Shift+T`): each opens a
reader in the main pane, so unread messages (by conversation, mentions first) and the threads
you're in (new replies first) are read where they are, without opening each. `R` marks
the current one read (in Teams too), `Shift+Esc` all of them, Enter opens it, Esc closes the reader.

The sidebar keeps what you use: channels you opened or added (`Ctrl+Shift+L` browses every
channel, page by page; `Alt+Enter` there adds one without opening it), starred conversations,
your own sections, unread chats and up to 15 with a message (or opened by you) in the last two
weeks, newest first; meeting chats sit apart under Meetings. A chat stays for good only when
starred: opened, it shows with the recent ones and ages out with them. Every other chat is in
the chat history (`Ctrl+Shift+K`, "All direct messages"): who, the last message and when,
searchable by name. Every meeting's chat is likewise in the meetings history (`Ctrl+Shift+M`,
"All meetings" under Meetings), searchable by its name or who was in it; both look further back
when you go past the end. A team's main channel goes by the team's name (`#Leadership`), and a channel
shows its team only when another in the sidebar has the same name; hover or the header gives the
whole name. `Delete` in the sidebar takes a conversation out; a chat comes back with its next
message. Conversations open with their newest messages and
load earlier ones as you scroll up.

Keys: `Ctrl+K` jump to a conversation (anything you can open, not only the sidebar); `Ctrl+F` search (`from:@name`, `in:#channel`,
`before:`/`after:`/`on:2026-11-25`, `has:file|link|image|reaction`, "phrases"; Enter searches,
Enter again opens the result); `Alt+↑/↓` previous or next conversation;
`Alt+Shift+↑/↓` previous or next unread; `F6`/`Tab` next pane; `Esc` marks read; `Shift+Esc`
marks everything read; in the timeline, `↑/↓` moves, `Enter` opens the thread, `+` adds a reaction (a picker, your recent emoji first; type to find one) and `u` marks the conversation unread from that message (in Teams too, for chats); the selected message, or the one under the mouse on the desktop, shows these as buttons too; `o` opens the
selected message's file or link, `j` joins its meeting (or the meeting chat's); on a message that failed to send, `r` sends it again and `x` discards it (its text goes back to the
draft); on your own message, `e` edits it and `Delete` deletes it (after asking), and `↑` in an empty
message box edits your last one (Enter saves, Esc cancels).
`Alt+Enter` starts a new line in a message; so does `Shift+Enter` where the terminal tells it
apart from `Enter`. The terminal app turns on the kitty keyboard protocol when the terminal has it
(kitty, Ghostty, foot, recent Alacritty and others), which is what makes `Shift+Enter` and `Shift+Esc`
work there.

Shortcuts can be changed: `keys.set` over the control channel or `set_shortcut` over MCP, or
by hand in the settings file (`~/.config/hallway/config.toml` on Linux, the platform's
config folder elsewhere):

```toml
[[shortcuts]]
command = "nav.quickSwitch"
keys = ["Ctrl+P"]

[[shortcuts]]
command = "chat.retry"
keys = ["Timeline: Ctrl+R"]   # a pane in front: only there (Sidebar, Timeline, Message box, …)
```

Times follow the system's zone and locale until you choose otherwise, with the `time.set`
command (over the control channel or MCP) or in the same file:

```toml
[time]
zone = "Europe/Berlin"   # or an offset, "+05:30"; leave out for the system's
hours = "12h"            # or "24h"
dates = "day-month"      # or "month-day"
```

Notifications: every new message in a one-to-one chat, and messages that mention you in group
chats and channels, on the Linux desktop, in the browser and in the terminal (docs/notifications.md).
`notifications.set` or `[notifications]` in the settings file chooses.

Colour themes: our own light and dark (following the system), or Solarized Light and Dark,
Catppuccin Latte, Frappé, Macchiato and Mocha, Gruvbox Light and Dark, Nord, Dracula, Tokyo Night,
Rosé Pine and Rosé Pine Dawn. Choose one with `--theme catppuccin-mocha`, the `appearance.set`
command, or the settings file (`[appearance] theme = "nord"`). The terminal app uses your
terminal's own colours unless you choose one.

`hallway-cli commands` lists every command with its keys; `keys.list` adds the defaults
and any clashes. Typing in a message box (letters, Enter to send, Alt+Enter, Backspace, Esc, Up)
is the box's own behaviour, not a shortcut.

## For agents

`.mcp.json` registers two MCP servers: `hallway` (headless) and `hallway-app`
(the app running with `--control 7990`). See `docs/mcp.md`, `docs/control-protocol.md`,
`docs/cli.md`, and `AGENTS.md` for the rules.

## Layout

See `docs/architecture.md`. In short: `model` → `provider` (the contract plug-ins speak) →
`engine` (session, commands, view) → `automation` (control methods) → `tui`, `ui-egui`,
`control` and `mcp` → `apps/`. Microsoft Graph sits beside them: `http` → `auth` → `graph`,
with `net` doing the desktop's I/O.

## Licence

MIT or Apache-2.0, at your option. Not affiliated with Microsoft; see `NOTICE`.
