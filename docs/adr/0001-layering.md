# ADR 0001: Layered crates with ports and adapters

* Status: accepted
* Date: 2026-12-06

## Context

kitx9-sweep has several surfaces (CLI, agent subset, MCP server, TUI, desktop
app, scheduled policy runner) and must run on macOS, Windows and Linux. The
logic that decides what is safe to delete must be identical everywhere and
testable without touching a real disk.

## Decision

Split the workspace into layers whose dependencies point inward only:

1. `kitx9-sweep-core`: domain and JSON output types. No I/O.
2. `kitx9-sweep-rules`: rule format, embedded rules, protected list. No I/O.
3. `kitx9-sweep-engine`: use cases plus port traits (`FileSystem`, `Trash`,
   `ProcessProbe`, `AuditLog`, `Approver`, `Scheduler`, `StateStore`,
   `Clock`, `ToolRunner`). All side effects go through ports.
4. `kitx9-sweep-platform`: adapters. The only crate with OS code, in
   `macos/`, `windows/` and `linux/` modules selected by `cfg(target_os)`,
   one file per port per OS.
5. Entry points: `kitx9-sweep-cli`, `kitx9-sweep-mcp`, and later the desktop
   app, which links the engine in-process.

The engine ships in-memory fakes for every port behind the `testing`
feature, so use cases are tested without a disk.

## Consequences

* Surfaces cannot diverge: they only translate input and output.
* OS work (new adapters) proceeds in parallel without touching the engine.
* Engine tests are fast and deterministic.
* A port change touches every adapter; ports are kept small for that reason.
