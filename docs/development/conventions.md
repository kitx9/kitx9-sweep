# Conventions

* **English only** in code, comments, docs and commit messages.
* **User-facing text** goes through message keys; add each key to both `crates/kitx9-sweep-core/i18n/en.toml` and `vi.toml`
  (mark untranslated values `# TODO(vi)`), or to `apps/desktop/ui/src/i18n/en.json` and `vi.json` for desktop-only UI strings. The default language is English.
* **OS code** only in `kitx9-sweep-platform/src/{macos,windows,linux,unix}/`, one file per port. A port change
  updates all three adapters.
* **Never follow links**: no symlinks, junctions or reparse points, when scanning or acting.
* **JSON field names and error codes are a contract**: a change needs a schema version bump,
  `just reference`, and `pnpm --dir apps/desktop/ui gen:types`.
* **Agent surfaces cannot approve**: no approval path in `agent …`, MCP or SDKs.
* **Decisions** worth remembering go in an ADR; planned work in a spec under `docs/specs/`.
* **Commits**: short imperative subject with a scope (`engine: dedup nested items`), body says why.
* **CI** is `workflow_dispatch` only. Nothing runs on push.
