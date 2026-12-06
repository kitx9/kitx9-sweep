# Layout

```text
crates/
  kitx9-sweep-core/       domain and JSON types, exit codes, i18n catalogs (i18n/en.toml, vi.toml)
  kitx9-sweep-rules/      rule TOML files (rules/), path templates, the protected list
  kitx9-sweep-engine/     use cases and port traits; in-memory fakes behind feature `testing`
  kitx9-sweep-platform/   port adapters: src/macos, src/windows, src/linux, src/unix (shared), src/common (portable)
  kitx9-sweep-mcp/        MCP server (stub, see docs/specs/mcp-server.md)
  kitx9-sweep-cli/        the kitx9-sweep binary
  xtask/                  generates docs/reference (`just reference`)
fuzz/                     cargo-fuzz targets, outside the workspace
scripts/                  install, demo home, README screenshots (terminal and desktop), English-only check (see scripts/README.md)
docs/
  adr/                    architecture decision records
  specs/                  planned work
  development/            this guide
  reference/              generated cli.json, mcp.json and JSON schemas; do not edit by hand
  releases/               release notes per version
apps/desktop/             desktop app (Tauri v2 in src-tauri/, outside the Cargo workspace; Vue 3 + Tailwind 4 UI in ui/, JSON catalogs in ui/src/i18n/, generated types in ui/src/api/types.gen.ts)
plugins/kitx9-sweep/      Claude Code plugin (planned)
sdk/                      client SDKs (planned)
.github/                  CI workflow, issue and pull request templates, README images
```

Dependencies point inward: cli and mcp → platform → engine → rules → core. See
[architecture](../architecture.md).
