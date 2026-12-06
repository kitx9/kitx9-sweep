<h1 align="center">kitx9-sweep</h1>

<p align="center">
  A disk cleaner for macOS, Windows and Linux that coding agents can drive, and only a human can approve.<br>
  The agent scans and plans; you type a four-character code; every change goes to the trash and can be undone.
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#for-agents">For agents</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="docs/architecture.md">Architecture</a> ·
  <a href="docs/threat-model.md">Threat model</a> ·
  <a href="docs/adr/">ADRs</a>
</p>

---

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-home-dark.png">
    <img alt="The kitx9-sweep desktop app on the Home page: the disk, one plan waiting for approval, trashed bytes pending, health checks and recent runs" src=".github/assets/desktop-home.png" width="800">
  </picture>
</p>

## Quick start

Download a build from [Releases](https://github.com/kitx9/kitx9-sweep/releases): the command line for macOS, Linux
and Windows, and the desktop app for macOS, Windows and Linux arm64. The builds are not signed yet; the release notes
say how to open them. Or build from source (Rust 1.88+, see [Build from source](#build-from-source)).

To install the command line in one step (the script checks the download against the release's `SHA256SUMS.txt`):

```sh
# macOS and Linux: installs to ~/.local/bin
curl -fsSL https://raw.githubusercontent.com/kitx9/kitx9-sweep/main/scripts/get.sh | sh
```

```powershell
# Windows PowerShell: installs to %LOCALAPPDATA%\Programs\kitx9-sweep
irm https://raw.githubusercontent.com/kitx9/kitx9-sweep/main/scripts/get.ps1 | iex
```

1. **Check the machine**: `kitx9-sweep doctor` reports permissions (Full Disk Access on macOS), local snapshots,
   the state directory and free space.
2. **Scan** (read-only): `kitx9-sweep scan` lists what can be cleaned, grouped by tool, with its risk and size.
3. **Plan**: `kitx9-sweep plan` picks the selected items, says why each is there and what it costs you to lose it,
   and prints a confirmation code.
4. **Approve** in your own terminal: `kitx9-sweep approve <plan hash>`, then type the code.
5. **Apply**: `kitx9-sweep apply --plan <plan file>` moves the items to the OS trash.
6. **Undo or purge**: `kitx9-sweep undo <run id>` puts everything back; `kitx9-sweep purge` empties what this tool
   trashed once it is old enough.

## How it works

### Scan first, change nothing

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-scan-dark.png">
    <img alt="The desktop app on the Scan page: cleanable items grouped by tool, with risk badges, estimated sizes and the reason for each" src=".github/assets/desktop-scan.png" width="800">
  </picture>
</p>

A scan only reads. Every item says why it is there and what it costs you to lose it, and sizes that are estimates
carry a `~`.

### Plan, then a human approves

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-plan-dark.png">
    <img alt="The desktop app on the Plan page: each item with its reason and cost, and the plan hash" src=".github/assets/desktop-plan.png" width="800">
  </picture>
</p>

A plan is a fixed list of paths, hashed with BLAKE3. Approval binds to that hash: change one item and the old
approval no longer applies. Approving needs a terminal and the code typed by hand.

Typing a code for every cache cleanup gets old, so a human can turn on **auto-approve** once
(`kitx9-sweep policy auto on`, which asks for the policy's own code). From then on, plans of regenerable and
re-download items run without a code; user data, native cleanup commands, a size limit and an expiry stay under
the human's control (`--allow-user-data`, `--allow-native-commands`, `--max-size 20G`, `--expires 30d`), and every
automatic run is recorded as approved by `policy`. `policy auto off` turns it off without a code.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-approve-dark.png">
    <img alt="The desktop app on the Approve page: the plan is waiting for approval and the confirmation code must be typed by hand" src=".github/assets/desktop-approve.png" width="800">
  </picture>
</p>

### Trash first, undo always

`apply` moves items to the OS trash (Finder Trash, the Windows Recycle Bin, the freedesktop trash) and writes the
audit log before each move. Trashed bytes are reported as *pending*, not freed, until `purge`.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-runs-dark.png">
    <img alt="The desktop app on the Runs page: a finished run with the result of each item, and Undo available" src=".github/assets/desktop-runs.png" width="800">
  </picture>
</p>

### Honest numbers, hard limits

- **Reclaimable** counts a hardlinked file only when every link to it is in the plan. Container tools report their
  own figure (`podman system df`, `docker system df`), or 0 marked as an estimate.
- **Risk levels**: `regenerable` (rebuilt on next use), `redownload` (fetched again), `user_data` (never selected
  by default) and `protected` (never planned).
- **Protected list**: credentials, cookies, keys, keychains and browser profiles never enter a plan, and neither
  does a directory a running process holds open (Chrome, Slack, VS Code…).
- **Age limits**: logs and crash reports are only picked after `min_age_days`.
- Symlinks, junctions and reparse points are never followed.

## For agents

`kitx9-sweep agent …` always speaks JSON and has no way to approve, nor to turn on or change auto-approve
(`agent policy` only reads it). When auto-approve is on and covers the plan, `agent apply` just runs it. Otherwise,
or when a plan is not approved yet, `agent apply` stops with exit code **75**, says what the human must run and,
in `policy_gaps`, why auto-approve did not cover it (`policy_off`, `user_data_item`, `over_max_bytes`…):

<p align="center">
  <img alt="kitx9-sweep agent apply on an unapproved plan: JSON pending_approval and exit code 75" src=".github/assets/agent-pending.png" width="800">
</p>

| Exit code | Meaning |
|---|---|
| 0 | Done |
| 1 | Error |
| 2 | Bad usage |
| 3 | Partly done (some items were skipped when re-checked; see the run) |
| 75 | Waiting for human approval |
| 77 | A permission is missing (see `doctor`) |

JSON output is versioned (`kitx9-sweep/scan@1`, `kitx9-sweep/item@1`…) with schemas in
[docs/reference/schemas](docs/reference/schemas) and the command list in [docs/reference/cli.json](docs/reference/cli.json).
Field names and codes stay in English whatever the language; text fields follow `--lang`.

## What it cleans

48 rules in [crates/kitx9-sweep-rules/rules](crates/kitx9-sweep-rules/rules), each with paths per OS, a risk, a reason and a
cost:

| Group | Examples |
|---|---|
| Xcode and simulators | DerivedData, device support, simulator caches (Archives are `user_data`) |
| Node.js | npm, pnpm, Yarn and Bun caches |
| Rust, Go, Python, Java | Cargo registry and git, Go build and module cache, pip and uv, Gradle and Maven |
| Package managers | Homebrew, CocoaPods, SwiftPM, NuGet |
| Containers | Docker and Podman, through their own prune commands only |
| Browsers | Chrome, Edge, Brave, Firefox and Safari caches, and browser-automation downloads |
| App caches, logs, temp | per-app caches, old logs and crash reports, temp files |

Where a tool has its own cleanup (`brew cleanup`, `pnpm store prune`, `podman system prune`), the plan runs that
command instead of deleting files, and marks the item as not undoable.

## Status

Early development (0.0.1). Working on macOS, Windows and Linux: `scan`, `plan`, `explain`, `approve`, `apply`,
`runs`, `undo`, `purge`, `doctor`, `policy show|auto on|auto off`, `tui` (Scan, Plan, Approve and Runs screens),
`agent scan|plan|apply|status|policy`, and the desktop app (`apps/desktop/`, with Home, Scan, Plan, Approve, Runs and
Doctor views and a tray icon). Not yet: the MCP server and `emergency`; these print a `not_implemented` JSON error.

The interface speaks English and Vietnamese (`--lang en|vi`, or `KITX9_SWEEP_LANG`; default English). The Vietnamese
catalog is still being translated.

## Build from source

Requires Rust 1.88 or later. [`just`](https://just.systems) is optional.

```sh
cargo build --release -p kitx9-sweep-cli
./target/release/kitx9-sweep --help
```

### Desktop app

The desktop app (`apps/desktop/`) is outside the Cargo workspace and requires Node.js 24 (see `apps/desktop/.nvmrc`),
`pnpm`, and Tauri v2 OS prerequisites. Its Doctor page runs the same checks as `kitx9-sweep doctor`: permissions, local
snapshots, the state directory and free space. See [apps/desktop/README.md](apps/desktop/README.md) for details.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-doctor-dark.png">
    <img alt="The desktop app on the Doctor page: permission, snapshot, state directory and free-space checks, all passing" src=".github/assets/desktop-doctor.png" width="800">
  </picture>
</p>

```sh
just desktop-dev     # run in development mode
just desktop-build   # build a debug bundle
just desktop-check   # UI typecheck + tests, Rust tests + clippy, debug bundle
```

## Verify

```sh
just test               # cargo test --workspace
just clippy             # clippy, warnings as errors
just check-all-targets  # clippy for macOS, Windows and Linux targets
just ci                 # fmt, clippy, tests, reference check, check-text, all targets
```

Tests use in-memory adapters and temporary directories; they never touch your real caches or trash. The GitHub
Actions workflow runs only when started by hand.

## Documentation

- [Architecture](docs/architecture.md): crates, ports and adapters, one binary and no daemon
- [Threat model](docs/threat-model.md): what approval protects against, and what it does not
- [ADRs](docs/adr/): layering, single binary, approval model and exit code 75, trash first and purge, i18n
- [Development guide](docs/development/index.md): layout, building, testing, conventions, releasing
- [Specs](docs/specs/): planned work (MCP server, Claude Code plugin, TUI, desktop app, releases)
- [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md), [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) and
  [TRADEMARKS.md](TRADEMARKS.md)

The desktop screenshots are the real Vue UI in headless Chromium, fed with the JSON the release CLI prints for a demo home directory with sample caches (`just screenshots-desktop`). The terminal image under [For agents](#for-agents) is the real command output (`just screenshots`).

## License

MIT. See [LICENSE](LICENSE).
