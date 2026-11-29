# Architecture

## Layers

`cargo xtask layers` checks these. Nothing below L6 depends on a UI toolkit, so front-ends can be
swapped and the engine builds for the web.

| Layer | Crate | Job |
|---|---|---|
| L0 | `model` | People, teams, conversations, messages, the `Clock` seam |
| L1 | `provider` | The provider contract: capabilities, requests and events as data, the `Network` seam |
| L1 | `fixtures` | Synthetic personas, scenario files, the fixture provider |
| L1 | `http` | HTTP requests and answers as data, the `Transport` seam, the scripted transport for tests |
| L2 | `auth` | Microsoft identity platform sign-in as data: PKCE, device code, renewal |
| L3 | `graph` | The Microsoft Graph provider (docs/graph.md) |
| L4 | `net` | Desktop only: HTTPS on worker threads, the OS keychain, sign-in flows |
| L4 | `web` | Web only: Graph through `fetch`, sign-in redirected back to the page, the browser's clock and randomness |
| L5 | `engine` | `Session`: commands, journal, view models, settling effects |
| L5 | `automation` | The control methods every host answers the same way (including `ui.key` and `ui.text`); the shared keymap; the reviewed states; scripts |
| L6 | `tui` | Draws the view with ratatui; `ui.render` |
| L6 | `ui-egui` | Draws the view with egui; screenshots for `ui.screenshot`; the desktop's PNG shots |
| L6 | `control` | The control channel (craft-control): server for the app, client for the CLI |
| L6 | `mcp` | MCP (craft-mcp-server) over a headless or remote backend |
| L6 | `settings` | What the apps keep on this computer: the settings file (craft-settings: shortcuts, time) and the saved copy of the account; never the headless host |
| L7 | `apps/hallway` (desktop), `apps/hallway-tui`, `apps/hallway-cli`, `apps/hallway-web` | Binaries |

## Data flow

1. **Every action is a command.** `Session::execute(id, params)` is the only way to change
   anything. Keys, the CLI, the control channel and MCP all reach it. `CommandSpec` holds the id,
   label, shortcut, parameter schema, effect, the capability it needs, and its `run` and
   `enabled` functions. A refused or failing command leaves the state as it was (never-crash
   rollback).
2. **Effects are data.** Commands never call a service. They queue `ProviderRequest`s.
   `Session::settle(provider)` hands those to the provider and applies the `ProviderEvent`s it
   reports until both are quiet. That makes runs deterministic: the same journal gives the same view.
3. **Everything visible is in the view.** `Session::view()` holds the final wording, order,
   counts, empty states and disabled-feature reasons. Front-ends draw it and decide nothing.
   `ui.inspect` returns it, so an agent judges exactly what a person sees.
4. **Capabilities decide what is available.** A command that needs a capability no provider
   offers is disabled, with the reason given. Unavailable features are listed in the view
   (`unavailable`), so the UI can show them disabled rather than pretend.

## The feedback loop

| Gate | What | Speed |
|---|---|---|
| Behaviour | `crates/engine/tests/it`: the command contract over personas | ~0.03 s |
| Journeys | `hallway-cli metrics`: keys per task against budgets | ~0.2 s |
| Screens | `crates/tui/tests/it` text snapshots; `shots` and `gallery` for review | ~0.1 s |
| Desktop | `crates/ui-egui/tests/it`: the egui front-end driven through its accessibility tree (no GPU); contrast of every colour token | ~0.1 s |
| Desktop shots | `cargo run -p hallway-ui-egui --example shots [-- --dark]`: the same states as PNGs, offscreen (wgpu), into the gallery | ~1 min first build, then seconds |
| Design review | Agent or person against `docs/design/rubric.md`; outcomes in `docs/design/decisions.md` | minutes |
| Live | `--control` plus `send`/MCP against the running app | seconds |

Both front-ends read keys through one keymap (`hallway_automation::keys`, a craft-keymap
`Keymap` with each pane as a scope and the person's overrides), so a shortcut works the same in
the terminal, on the desktop and over `ui.key`. The desktop's focused pane holds
egui's focus and takes Tab, arrows and Esc for the keymap, so screen readers follow it.
