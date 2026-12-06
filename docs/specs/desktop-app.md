# Desktop app

Status: in progress (scaffold and Scan view done) · Priority: P3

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

`apps/desktop/src-tauri` joins the Cargo workspace only when this work starts, so the CLI build does not need
the Tauri toolchain until then.

## Done when

The app builds on all three OSes, approves a plan an agent created, and the CLI sees the approval.
