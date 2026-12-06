# Specs

Specs for work that is planned but not built yet. Each one says what to build, where it goes, what it must
not do and how to know it is done. When a spec is built, move its lasting decisions into an ADR in
[`docs/adr/`](../adr/) and mark the spec done here.

| Spec | Goes in | Priority | Status |
|---|---|---|---|
| [Scan and plan fixes](scan-and-plan-fixes.md) | `crates/kitx9-sweep-engine`, `crates/kitx9-sweep-cli` | P0 | planned |
| [Agent status](agent-status.md) | `crates/kitx9-sweep-cli`, `crates/kitx9-sweep-engine` | P0 | done |
| [Claude Code plugin](claude-code-plugin.md) | `.claude-plugin/`, `plugins/kitx9-sweep/` | P1 | planned |
| [MCP server](mcp-server.md) | `crates/kitx9-sweep-mcp` | P1 | planned |
| [Audit hash chain](audit-hash-chain.md) | `crates/kitx9-sweep-engine`, `crates/kitx9-sweep-platform` | P2 | planned |
| [TUI](tui.md) | `crates/kitx9-sweep-cli` (feature `tui`) | P2 | in progress |
| [Releases](releases.md) | `.github/workflows/`, `docs/releases/` | P2 | planned |
| [Repository hygiene](repo-hygiene.md) | repository root, `.github/` | P2 | partly done |
| [Desktop app](desktop-app.md) | `apps/desktop/` | P3 | in progress |
| [SDKs](sdk.md) | `sdk/` | P3 | planned |

P0 is a bug or a gap in a command that already exists. P3 waits until the parts above it ship.
