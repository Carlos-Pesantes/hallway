# MCP

`hallway-cli mcp` serves MCP on stdio through craft-mcp-server. It refuses to start
without `--automation-read-root` and `--automation-write-root`. Tools read files only in the
first folder and write files only in the second (AGENTS.md rule 18).

| Mode | Command |
|---|---|
| Headless (fixture persona) | `hallway-cli mcp --scenario busy-org --automation-read-root scenarios --automation-write-root out/agent` |
| The running app | `hallway-cli mcp --connect 7990 --automation-read-root scenarios --automation-write-root out/agent` |

The repository's `.mcp.json` registers both for Claude Code: `hallway` and
`hallway-app`.

| Tool | Does |
|---|---|
| `inspect` | Everything on screen as JSON, and the commands available now |
| `list_commands` | Every command with its schema and whether it can run now |
| `execute_command` | Runs any command |
| `list_shortcuts` / `set_shortcut` | Every shortcut with its keys; give a command other keys, or its defaults back (`reset`). The running app saves the change |
| `render` | The screen as text |
| `screenshot` | The desktop window as a PNG (with `--connect` to `hallway --control`); read `inspect` with it |
| `press_keys` | Keys separated by spaces: `Ctrl+K i n c Enter` |
| `read_messages` | A conversation's messages |
| `send_message` | Posts a message or thread reply |
| `send_file` | Shares a file from inside the read root (refuses paths outside it) |
| `journal` / `save_journal` | The replayable journal; saved as a script inside the write root |
| `load_scenario` | Headless only: a persona, or a scenario file inside the read root |

Resources: `app://state` and `app://commands`.
