# Desktop app

Status: in progress (Scan, Plan, Approve and Runs views done; tray in progress) · Priority: P3

A desktop app for people who do not use a terminal, in `apps/desktop/`, built with Tauri v2 so one code base
serves macOS, Windows and Linux.

## Shape

* The Rust side links `kitx9-sweep-engine` and `kitx9-sweep-platform` directly as Tauri commands. It never
  shells out to the CLI.
* The web side shows the same four views as the [TUI](tui.md): scan, plan, approve, runs.
* A tray (menu bar) icon shows pending plans from agents and opens the approve view.
* Approval records `by: gui`. Optional Touch ID (macOS) and Windows Hello before approving.
* English and Vietnamese, from the same message catalogs.

## Workspace

`apps/desktop/src-tauri` is excluded from the root Cargo workspace (`exclude = ["fuzz", "apps/desktop/src-tauri"]`
in `Cargo.toml`) and keeps its own `Cargo.lock`, so CLI builds do not need the Tauri or Node toolchains.

## Done when

The app builds on all three OSes, approves a plan an agent created, and the CLI sees the approval.
