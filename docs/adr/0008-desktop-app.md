# ADR 0008: Desktop app outside the Cargo workspace

* Status: accepted
* Date: 2026-12-06

## Context

Users who do not use a terminal need a native desktop app on macOS, Windows and
Linux. Bundling Tauri v2 and a Node/pnpm frontend directly into the root Cargo
workspace would force every CLI build and Rust CI job to install Tauri system
libraries and Node toolchains.

## Decision

* Build the desktop app in `apps/desktop/` using **Tauri v2** (`src-tauri/`)
  and **Vue 3 + TypeScript + Tailwind CSS 4** (`ui/`), linking
  `kitx9-sweep-engine` and `kitx9-sweep-platform` directly in-process.
* Exclude `apps/desktop/src-tauri` from the root Cargo workspace (`exclude` in
  `Cargo.toml`) and keep its own `Cargo.lock` and `apps/desktop/ui/pnpm-lock.yaml`.
* Generate TypeScript API types (`apps/desktop/ui/src/api/types.gen.ts`) from
  `docs/reference/schemas/*.json` via `pnpm gen:types` rather than hand-writing
  contract types.
* Keep desktop UI translations in JSON catalogs (`apps/desktop/ui/src/i18n/en.json`
  and `vi.json`), separate from the core TOML catalogs used by CLI and TUI.

## Consequences

* CLI-only contributors and `just ci` do not need Node.js, pnpm or Tauri
  system dependencies.
* Desktop builds and checks run separately via `just desktop-check`.
* Schema changes in `kitx9-sweep-core` require regenerating `docs/reference/`
  (`just reference`) and then `pnpm --dir apps/desktop/ui gen:types`.
