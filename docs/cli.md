# hallway-cli

The desktop app is `hallway` (`--scenario`, `--graph`, `--dark`, `--control [PORT]`); the terminal app is
`hallway-tui` (the same options but `--dark`, plus `--images auto|kitty|sixel|blocks|off`;
see docs/images.md, and `--no-mouse`). The terminal app takes the mouse as the desktop does: the
wheel scrolls the pane under the pointer without selecting anything (the top of the messages
loads older ones), and a click does what it does there (open a conversation, toggle a section,
select a message, open its thread, toggle a reaction, show a picture big (right-click opens its
file where it is kept), open a file or link, join a meeting, pick
a row in a list, focus the message box, answer Delete/Keep, dismiss a notice, close the thread).
With the mouse on, select text with Shift held (Option on macOS); `--no-mouse` leaves the mouse
to the terminal. Both take the control channel described in
docs/control-protocol.md; `ui.screenshot` needs the desktop.

| Subcommand | Example |
|---|---|
| `commands [--search S] [--json]` | `hallway-cli commands --search thread` |
| `run [--scenario S] [--cmd STEP]… [--script FILE] [--print screen\|inspect\|journal\|none]` | `hallway-cli run --cmd nav.nextUnread --cmd 'chat.send={"text":"on it"}'` |
| `send PORT METHOD [JSON]` | `hallway-cli send 7990 ui.key '{"key":"Ctrl+K"}'` |
| `mcp [--connect PORT] [--scenario S] --automation-read-root DIR --automation-write-root DIR` | see docs/mcp.md |
| `shots [--out DIR]` | Every persona × state as `.txt` (the screen) and `.json` (`ui.inspect`) |
| `gallery [--in DIR] [--out FILE]` | An HTML contact sheet of the shots |
| `metrics [--journeys DIR] [--json]` | Actions per journey against budgets; exits non-zero on a miss |
| `login [--device-code] [--client-id ID] [--tenant T]` | Sign in; tokens go to the OS keychain (docs/graph.md) |
| `logout`, `status` | Forget the sign-in; say whether one is saved (no secrets shown) |
| `check` | Ask Microsoft Graph what the apps ask on opening and print each answer's status, error, count and time, following every page of the lists the apps wait for (no content, names or tokens): for when the account opens empty or slowly |
| `shape PATH` | One read-only `GET` of a Graph path (`/chats/{id}/messages?$top=3`) printed as its shape: field names, value types and lengths, ids and kind fields (`contentType`, `messageType`, `@odata.type`), attachments' cards as their own shapes, and HTML as its tag and attribute names (with the values of attributes that name a kind: `itemtype`, `itemid`, `rel`, `target`, …); `--beta` asks Graph's preview API instead. No text anyone wrote, names, addresses or tokens: for seeing where Graph keeps something |
| `provider check EXE` | Not available yet (provider contract v1); says so and exits non-zero |

A script step is `id`, `id {json}`, `id={json}`, or a journal line `{"command": …, "params": …}`.
Blank lines and `#` comments are skipped. The first failing step stops the run, and the error
names its line.
