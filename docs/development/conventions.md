# Conventions

* **English only** in code, comments, docs and commit messages.
* **User-facing text** goes through message keys; add each key to both `crates/kitx9-sweep-core/i18n/en.toml` and `vi.toml`
  (mark untranslated values `# TODO(vi)`). The default language is English.
  * Desktop-only UI strings (labels, dialogs, aria-labels) live in `apps/desktop/ui/src/i18n/en.json` and `vi.json`
    using camelCase keys under page/component namespaces, with identical keys in both files.
  * Shared domain labels (`risk`, `category`, `plan_status`, `run_status`) are generated from the core TOML catalogs into
    `apps/desktop/ui/src/i18n/shared/{en,vi}.json` via `pnpm --dir apps/desktop/ui gen:i18n` (checked in `just desktop-check`
    with `check:i18n`); do not duplicate or hand-edit them in the desktop JSON files.
* **OS code** only in `kitx9-sweep-platform/src/{macos,windows,linux,unix}/`, one file per port. A port change
  updates all three adapters.
* **Never follow links**: no symlinks, junctions or reparse points, when scanning or acting.
* **JSON field names and error codes are a contract**: a change needs a schema version bump,
  `just reference`, and `pnpm --dir apps/desktop/ui gen:types`.
* **One casing rule in JSON: `snake_case`** for field names, error codes and every enum value or tag
  (`user_data`, `native_command`, `in_trash`, `identity_mismatch`, `pending_approval`). Never kebab-case or
  camelCase. Rust enums use `#[serde(rename_all = "snake_case")]`; the exception is single-word values.
  Rule ids and file names (`app-cache.vscode`, `app-cache.toml`)
  are identifiers, not enum values, and keep their hyphens.
* **Views live in core**: every JSON document a surface prints (runs, run-detail, undo, purge, pending, plan-view)
  is defined once in `kitx9-sweep-core/src/output.rs` with `JsonSchema` and registered in `schema::all`. The CLI,
  MCP and desktop use those types; none keeps its own copy.
* **Statuses, skip reasons and durations in human output** go through message keys (`run_status.*`,
  `apply.reason.*`, `ticket_skip.*`, `duration.*`), never raw codes.
* **Human-readable values come from one module**, `kitx9-sweep-core/src/display.rs`: sizes (`1.5 KiB`, binary
  units), durations (`duration.*` keys), times and short hashes (the first 12 characters of a plan hash, in every
  list, title and tray entry). Surfaces never keep their own formatter. The desktop UI mirrors the same text
  in `apps/desktop/ui/src/format.ts` and `i18n/index.ts`.
* **Time zone policy: local time with the UTC offset shown**, as `2026-12-07 06:00 +07:00`, on every surface
  (CLI, TUI, desktop). The offset is the one in force at that instant, read through the platform crate; core takes
  it as an argument and does no I/O. JSON documents keep UTC milliseconds (`Timestamp`) and never carry a rendered
  time. Never print a bare `UTC` or `Z` time in human output.
* **One plan-file loader**: `approve`, `apply` and `agent status` load their `<plan-hash|file>` argument with
  `plan_file::load_plan_target`: links are refused, files over 16 MiB are refused, and a plan hash is exactly 64
  lowercase hex characters (no case folding).
* **One approval check**: every human approver (tty, tui, gui) decides with `PlanHash::matches_code`.
* **One engine error mapper**: `EngineError::view(lang)` builds the `error@3` document; surfaces never map error
  codes themselves.
* **Case-insensitive paths**: ask `Os::case_insensitive()` (macOS and Windows); never match on `Os` variants for it.
* **Agent surfaces cannot approve**: no approval path in `agent …`, MCP or SDKs, and no way to write the
  auto-approve policy (`agent policy` only reads it; ADR 0010).
* **Decisions** worth remembering go in an ADR; planned work in a spec under `docs/specs/`.
* **Commits**: short imperative subject with a scope (`engine: dedup nested items`), body says why.
* **CI** is `workflow_dispatch` only. Nothing runs on push.
