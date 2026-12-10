<p align="center">
  <img alt="" src=".github/assets/app-icon.png" width="128">
</p>

<h1 align="center">kitx9-sweep</h1>

<p align="center">
  A disk cleaner for macOS, Windows and Linux.<br>
  Scan your disk, see what takes space, move it to Trash and undo anytime — with a CLI and agent workflow built in.
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#history-and-undo">History and undo</a> ·
  <a href="#settings">Settings</a> ·
  <a href="#for-developers-and-ai-agents">For developers and AI agents</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="docs/architecture.md">Architecture</a> ·
  <a href="docs/threat-model.md">Threat model</a> ·
  <a href="docs/adr/">ADRs</a>
</p>

---

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-results-list-dark.png">
    <img alt="The desktop app showing scan results: a list of about 24.8 GB found, grouped with Projects first, a Details pane for the selected project, and a bar with about 19.3 GB selected and a Clean button. The sidebar has Smart Scan and History under Clean up, and Settings under App" src=".github/assets/desktop-results-list.png" width="800">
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

The desktop app walks through four steps: **Smart Scan**, **Scanning**, **Results** and **Cleaned**. Its sidebar has
two groups: **Clean up** (Smart Scan and History) and **App** (Settings).

### 1. Start with Smart Scan

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-smart-scan-dark.png">
    <img alt="The Smart Scan page: a disk card with 64.2 GB available of 500 GB and about 24.8 GB to clean at the last scan, a large round Scan button, and a list of what a scan looks at with the size found last time on each row" src=".github/assets/desktop-smart-scan.png" width="800">
  </picture>
</p>

The disk card shows how much space is used and free, and how much of it the last scan found cleanable. Under the
**Scan** button, one list says what Smart Scan looks at: app and developer caches, temporary build files, **Project
builds** (`node_modules`, `target` and `.venv` in projects you have not opened lately), old logs and crash reports,
and other leftovers such as old installers. Nothing changes on your disk until you press **Clean**.

### 2. Watch the scan run

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-scanning-dark.png">
    <img alt="A scan in progress: the Scan button has turned into a progress ring at 61 percent with about 16.7 GB found, caches and build files are ticked off with their sizes, project builds are being scanned, and a Stop button sits in the toolbar" src=".github/assets/desktop-scanning.png" width="800">
  </picture>
</p>

A scan is read-only. The button turns into the progress ring, each row is ticked off as it finishes, and an estimate
(`~`) of what was found so far counts up. You can stop it at any time with **Stop** or `Esc`.

### 3. Review results as a List or Map

Results open in **List**, which shows every item, with the **Projects** group first and the rest grouped by tool:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-results-list-dark.png">
    <img alt="The results as a list: the Projects group first, with three build folders ticked and a recently used project left out because it was used 3 days ago, then Xcode, Node.js, AI coding assistants and Rust. Every row has a label such as Rebuilds itself, Downloads again when needed or Check first" src=".github/assets/desktop-results-list.png" width="800">
  </picture>
</p>

Every item says what removing it means: **Rebuilds itself**, **Downloads again when needed** or **Check first**.
Safe caches and build files start ticked. Items that may hold files you want to keep are marked **Check first** and
start unticked. Items cleaned by a tool's own Terminal command cannot be undone, so they cannot be ticked here.

The Details pane on the right says what the selected item is and what happens if it goes. For a **Check first**
folder it also lists the largest things inside, each with **Show in Finder**.

Switch to **Map** to see every item sized by the space it uses: filled tiles will be cleaned, striped ones are left
out. Click a tile to inspect it, or double-click a group to zoom in.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-results-map-dark.png">
    <img alt="The results as a map: one frame per group, such as Xcode, Projects, Node.js and AI coding assistants, with a tile per item sized by the space it uses; left-out items are striped" src=".github/assets/desktop-results-map.png" width="800">
  </picture>
</p>

**Projects** lists the build folders inside your project folders, named by project, with when each was last used. A
project used in the last 14 days is left out, and its row says so.

### 4. Move to Trash, undo anytime

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-clean-confirm-dark.png">
    <img alt="A dialog in the middle of the window titled Move 1 item you should check, listing the ticked Xcode archives with Show in Finder and their size, with Cancel and Move to Trash buttons" src=".github/assets/desktop-clean-confirm.png" width="800">
  </picture>
</p>

Pressing **Clean** moves the ticked items to the Trash at once. Only when you have ticked a **Check first** item does
the app ask first: it lists those items, and **Move to Trash** goes ahead.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-cleaned-dark.png">
    <img alt="The result of a clean: a green check mark, about 19.3 GB moved to Trash from 12 items, available space going from 64.2 GB to 83.5 GB once the Trash is emptied, and Undo, Empty Trash and Done buttons" src=".github/assets/desktop-cleaned.png" width="800">
  </picture>
</p>

Everything moves to the OS Trash (Finder Trash, the Windows Recycle Bin or the freedesktop trash) with an audit log
written before each move. Trashed bytes stay reported as *moved to Trash* — never freed — until you empty the Trash,
and **Undo** puts every file back where it was and takes you back to the results.

## History and undo

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-history-dark.png">
    <img alt="The History page: cleans under Today, Yesterday and Earlier, each with its size, item count and whether it ran in the app or by an agent; two are still in Trash with an Undo button, one is emptied, and an Empty Trash button sits in the toolbar" src=".github/assets/desktop-history.png" width="800">
  </picture>
</p>

**History** lists past cleans, whether you ran each one in the app or an agent did, and how much is still sitting in
Trash. You can undo any clean whose files are still in Trash, or empty what kitx9-sweep trashed once you are sure.

### Honest numbers, hard limits

- **Estimates keep `~`**: sizes from a scan are estimates and carry a `~`; trashed bytes are *pending in Trash* until
  emptied or purged.
- **Reclaimable** counts a hardlinked file only when every link to it is in the plan. Container tools report their
  own figure (`podman system df`, `docker system df`), or 0 marked as an estimate.
- **Risk levels**: `regenerable` (**Rebuilds itself** in the app), `redownload` (**Downloads again when needed**),
  `user_data` (**Check first**, never selected by default) and `protected` (never planned).
- **Protected list**: credentials, cookies, keys, keychains and browser profiles never enter a plan, and neither
  does a directory a running process holds open (Chrome, Slack, VS Code…).
- **Age limits**: logs and crash reports are only picked after `min_age_days`.
- Symlinks, junctions and reparse points are never followed.

## Settings

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-settings-dark.png">
    <img alt="The Settings page: General with appearance, language and Full Disk Access, Project folders with one folder auto-detected and one added by the user, Exclusions with two folders, and Developer tools collapsed" src=".github/assets/desktop-settings.png" width="800">
  </picture>
</p>

- **General**: appearance (follow the system, light or dark), language, and whether Full Disk Access is on.
- **Project folders**: where Smart Scan looks for project build folders, never your whole home folder. Folders the
  app found are marked **Auto-detected**; you can add your own, remove any, or reset the list.
- **Exclusions**: nothing inside these folders is ever scanned or cleaned.
- **Developer tools**: closed by default, for [AI agents and the command line](#for-developers-and-ai-agents). You do
  not need it to clean your computer.

<a id="for-agents"></a>

## For developers and AI agents

Open **Settings > Developer tools** in the desktop app to reach the developer and agent views (**Scan**, **Plan**,
**Approve**, **Runs**, **Doctor**) and the **Auto-approve** policy.

Pressing **Clean** in the desktop app approves only the plan you built there
([ADR 0011](docs/adr/0011-in-app-confirmation.md)). Any plan made outside that flow — by the CLI, `kitx9-sweep agent`,
or the MCP server — is a fixed list of paths hashed with BLAKE3 and still requires a human to type its four-character
confirmation code in a terminal or the app's Approve view ([ADR 0003](docs/adr/0003-approval-model.md)), unless covered
by an auto-approve policy you turned on ([ADR 0010](docs/adr/0010-auto-approve-policy.md)).

Typing a code for every cache cleanup gets old, so a human can turn on **auto-approve** once
(`kitx9-sweep policy auto on`, or in **Settings > Developer tools**, which asks for the policy's own code). From then on,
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

58 rules in [crates/kitx9-sweep-rules/rules](crates/kitx9-sweep-rules/rules), each with paths per OS, a risk, a reason and a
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
| AI coding assistants | chat sessions of folders that no longer exist (`user_data`), old command-line versions |

Where a tool has its own cleanup (`brew cleanup`, `pnpm store prune`, `podman system prune`), the plan runs that
command instead of deleting files, and marks the item as not undoable.

## Status

Early development (0.0.2). Working on macOS, Windows and Linux: `scan`, `plan`, `explain`, `approve`, `apply`,
`runs`, `undo`, `purge`, `doctor`, `policy show|auto on|auto off`, `tui` (Scan, Plan, Approve and Runs screens),
`agent scan|plan|apply|status|policy`, and the desktop app (`apps/desktop/`, with Smart Scan, Scanning, Results List and
Map, Cleaned, History, Settings with project folders, exclusions and Developer tools (Scan, Plan, Approve, Runs,
Doctor and auto-approve), plus a tray icon).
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
`pnpm`, and Tauri v2 OS prerequisites. Its Doctor page (under **Settings > Developer tools**) runs the same checks as
`kitx9-sweep doctor`: permissions, local snapshots, the state directory and free space. See
[apps/desktop/README.md](apps/desktop/README.md) for details.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-doctor-dark.png">
    <img alt="The Doctor page: Full Disk Access, local snapshots, state directory and free space checks all passing, above the version, system, language and folder details" src=".github/assets/desktop-doctor.png" width="800">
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
