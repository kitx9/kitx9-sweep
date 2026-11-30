# kit9-sweep

An agent-first disk cleaner for macOS, Windows and Linux, with a Rust core.

Status: early development (M0 skeleton). Commands exist but most report
`not_implemented`.

* **One engine, many surfaces**: CLI, an `agent` subset that always speaks
  JSON, an MCP server, a TUI, and later a desktop app.
* **Plan → human approval → apply**, reversible through the OS trash and
  `undo`, with an audit log.
* **Honest numbers**: reclaimable bytes exclude hardlinks still in use, and
  trashed bytes are not counted as freed until `purge`.
* **Hard protected list**: credentials, cookies, keys and directories held by
  running processes never enter a plan.
* English and Vietnamese (`--lang en|vi`, default English).

```sh
cargo run -p kit9-sweep-cli -- --help
cargo run -p kit9-sweep-cli -- doctor
```

Docs: [architecture](docs/architecture.md), [threat model](docs/threat-model.md),
[ADRs](docs/adr/), [contributing](CONTRIBUTING.md), [security](SECURITY.md).

License: MIT.
