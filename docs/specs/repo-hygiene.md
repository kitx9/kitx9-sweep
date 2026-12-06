# Repository hygiene

Status: partly done · Priority: P2

## Done in this change

* `CODE_OF_CONDUCT.md`, `TRADEMARKS.md`, `.editorconfig`
* `.github/ISSUE_TEMPLATE/` (bug report, feature request, config) and `.github/pull_request_template.md`
* `docs/development/` and `docs/releases/`
* `scripts/`: install (sh and PowerShell), demo home, screenshots, English-only text check (`just check-text`, part of `just ci`)

## Still to do

* `.github/dependabot.yml` for Cargo and GitHub Actions, weekly. Dependabot pull requests must not start
  workflows on their own: CI stays `workflow_dispatch` only.
* `.gitleaks.toml` and a `just secrets` target that runs gitleaks locally.
* `just deny` with `cargo-deny` for licenses and advisories, added to `just ci`.
* Move `CONTRIBUTING.md` details that duplicate `docs/development/` into links.
