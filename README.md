<h1 align="center">kitx9-sweep</h1>

<p align="center">
  A disk cleaner for macOS, Windows and Linux.<br>
  Scan your disk, see what takes space, move it to Trash and undo anytime — with a CLI and agent workflow built in.
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#history-and-undo">History and undo</a> ·
  <a href="#for-developers-and-ai-agents">For developers and AI agents</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="docs/architecture.md">Architecture</a> ·
  <a href="docs/threat-model.md">Threat model</a> ·
  <a href="docs/adr/">ADRs</a>
</p>

---

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-results-map-dark.png">
    <img alt="The kitx9-sweep desktop app showing scan results as a space map: ~15.5 GB found across Xcode, Node.js, Rust, Python and Logs, with a Details pane and Clean bar" src=".github/assets/desktop-results-map.png" width="800">
  </picture>
</p>

## Quick start

Download a build from [Releases](https://github.com/kitx9/kitx9-sweep/releases): the desktop app for macOS, Windows and
Linux arm64, and the command line for macOS, Linux and Windows. The builds are not signed yet; the release notes say
how to open them. Or build from source (Rust 1.88+, see [Build from source](#build-from-source)).

To install the command line in one step (the script checks the download against the release's `SHA256SUMS.txt`):

```sh
# macOS and Linux: installs to ~/.local/bin
curl -fsSL https://raw.githubusercontent.com/kitx9/kitx9-sweep/main/scripts/get.sh | sh
```

```powershell
# Windows PowerShell: installs to %LOCALAPPDATA%\Programs\kitx9-sweep
irm https://raw.githubusercontent.com/kitx9/kitx9-sweep/main/scripts/get.ps1 | iex
```

From the command line:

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

The desktop app walks through four steps: **Smart Scan**, **Scanning**, **Results** and **Cleaned**.

### 1. Start with Smart Scan

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-smart-scan-dark.png">
    <img alt="The desktop app on the Smart Scan page: overview of caches, build files and logs, free disk space in the corner and a round Scan button" src=".github/assets/desktop-smart-scan.png" width="800">
  </picture>
</p>

Smart Scan checks caches, temporary build files and old logs without touching anything on your disk.

### 2. Watch the scan run

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-scanning-dark.png">
    <img alt="The desktop app mid-scan: progress ring at 66 percent with ~10.5 GB found and a live list of checked locations" src=".github/assets/desktop-scanning.png" width="800">
  </picture>
</p>

A scan is read-only. You see each location as it is checked and an estimate (`~`) of what was found so far, and you
can stop it at any time.

### 3. Review results as a Map or List

The **Map** view (shown at the top) sizes each group by the space it uses; click any block to inspect its paths and
what removing it means, or double-click a group to look inside. Switch to **List** to see every item grouped by tool:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-results-list-dark.png">
    <img alt="The desktop app on the Results page in List view: items grouped by Xcode, Node.js, Rust, Python and Logs, with Xcode archives unticked as Check first and pnpm package store locked for Terminal" src=".github/assets/desktop-results-list.png" width="800">
  </picture>
</p>

Safe caches and build files start ticked. Items that may be worth keeping (such as Xcode archives) start unticked and
are marked **Check first**. Items cleaned by a tool's own Terminal command cannot be undone, so they stay locked out
of one-click cleans.

### 4. Confirm, move to Trash, undo anytime

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-clean-confirm-dark.png">
    <img alt="The Clean confirmation sheet in the desktop app: Move ~14.4 GB (9 items) to Trash, with a Check first warning and checkbox for Xcode archives" src=".github/assets/desktop-clean-confirm.png" width="800">
  </picture>
</p>

Pressing **Clean** opens a confirmation sheet; if you ticked any **Check first** item, you confirm that you looked at
it before Clean is enabled. Confirming in the app counts as your approval for the items you picked there
([ADR 0011](docs/adr/0011-in-app-confirmation.md)).

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-cleaned-dark.png">
    <img alt="The desktop app on the Cleaned page: ~12.6 GB moved to Trash, free space before and after emptying Trash, and Undo and Empty Trash buttons" src=".github/assets/desktop-cleaned.png" width="800">
  </picture>
</p>

Everything moves to the OS Trash (Finder Trash, the Windows Recycle Bin or the freedesktop trash) with an audit log
written before each move. Trashed bytes stay reported as *moved to Trash* — never freed — until you empty the Trash,
and **Undo** puts every file back where it was.

## History and undo

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-history-dark.png">
    <img alt="The desktop app on the History page: three past cleans showing sizes moved to Trash, how each was approved, what is still in Trash, Undo buttons and an Empty Trash button" src=".github/assets/desktop-history.png" width="800">
  </picture>
</p>

**History** lists past cleans, how each was approved (in the app, by auto-approve, or by an agent with a typed code),
and how much is still sitting in Trash. You can undo any clean whose files are still in Trash, or empty what
kitx9-sweep trashed once you are sure.

### Honest numbers, hard limits

- **Estimates keep `~`**: sizes from a scan are estimates and carry a `~`; trashed bytes are *pending in Trash* until
  emptied or purged.
- **Reclaimable** counts a hardlinked file only when every link to it is in the plan. Container tools report their
  own figure (`podman system df`, `docker system df`), or 0 marked as an estimate.
- **Risk levels**: `regenerable` (rebuilt on next use), `redownload` (fetched again), `user_data` (never selected
  by default) and `protected` (never planned).
- **Protected list**: credentials, cookies, keys, keychains and browser profiles never enter a plan, and neither
  does a directory a running process holds open (Chrome, Slack, VS Code…).
- **Age limits**: logs and crash reports are only picked after `min_age_days`.
- Symlinks, junctions and reparse points are never followed.

<a id="for-agents"></a>

## For developers and AI agents

Open **Settings > Advanced** in the desktop app to reach the developer and agent views (**Scan**, **Plan**,
**Approve**, **Runs**, **Doctor**) and the **Auto-approve** policy:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-settings-advanced-dark.png">
    <img alt="The desktop app on Settings with Advanced expanded: links to Scan, Plan, Approve, Runs and Doctor, and the Auto-approve policy controls" src=".github/assets/desktop-settings-advanced.png" width="800">
  </picture>
</p>

Pressing Clean after the in-app confirmation approves only a plan you built in the desktop app
([ADR 0011](docs/adr/0011-in-app-confirmation.md)). Any plan made outside that flow — by the CLI, `kitx9-sweep agent`,
or the MCP server — is a fixed list of paths hashed with BLAKE3 and still requires a human to type its four-character
confirmation code in a terminal or the app's Approve view ([ADR 0003](docs/adr/0003-approval-model.md)), unless covered
by an auto-approve policy you turned on ([ADR 0010](docs/adr/0010-auto-approve-policy.md)).

Typing a code for every cache cleanup gets old, so a human can turn on **auto-approve** once
(`kitx9-sweep policy auto on`, or in **Settings > Advanced**, which asks for the policy's own code). From then on,
plans of regenerable and re-download items run without a code; user data, native cleanup commands, a size limit and an
expiry stay under the human's control (`--allow-user-data`, `--allow-native-commands`, `--max-size 20G`,
`--expires 30d`), and every automatic run is recorded as approved by `policy`. `policy auto off` turns it off without
a code.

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

JSON output is versioned (`kitx9-sweep/scan@5`, `kitx9-sweep/item@5`…) with schemas in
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
`agent scan|plan|apply|status|policy`, and the desktop app (`apps/desktop/`, with Smart Scan, Scanning, Results Map and
List, Cleaned, History, Settings > Advanced with Scan, Plan, Approve, Runs, Doctor and auto-approve, plus a tray icon).
Not yet: the MCP server and `emergency`; these print a `not_implemented` JSON error.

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
`pnpm`, and Tauri v2 OS prerequisites. Its Doctor page (under **Settings > Advanced**) runs the same checks as
`kitx9-sweep doctor`: permissions, local snapshots, the state directory and free space. See
[apps/desktop/README.md](apps/desktop/README.md) for details.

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
- [ADRs](docs/adr/): layering, single binary, approval model and exit code 75, trash first and purge, i18n, in-app confirmation
- [Development guide](docs/development/index.md): layout, building, testing, conventions, releasing
- [Specs](docs/specs/): planned work (MCP server, Claude Code plugin, TUI, desktop app, releases)
- [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md), [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) and
  [TRADEMARKS.md](TRADEMARKS.md)

The desktop screenshots are the real Vue UI in headless Chromium, fed with fixed demo data (`just screenshots-desktop`). The terminal image under [For developers and AI agents](#for-developers-and-ai-agents) is the real command output (`just screenshots`).

## License

MIT. See [LICENSE](LICENSE).
