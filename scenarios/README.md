# Scenarios

Scenario files for `--scenario <file>` and the MCP `load_scenario` tool. The built-in personas
(`busy-org`, `new-user`, `rtl-long-names`, `flaky-network`) live in code:
`crates/fixtures/src/personas.rs`. Check that a file loads:

```sh
cargo run -p hallway-cli -- run --scenario scenarios/mine.json --print none
```

The format is `hallway_fixtures::Scenario` as JSON (camelCase): `name`, `description`,
`provenance`, `now`, `me`, `people`, `teams`, `conversations`, `messages`, optional
`capabilities` and `failOnce`.

Rules (AGENTS.md 20 and 24): synthetic data only, no real people, organisations or message
content; every file says where it came from in `provenance`.
