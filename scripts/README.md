# Scripts

Helper scripts for development. Everyday tasks go through the [`justfile`](../justfile); these scripts are what
some of its recipes call. Each one is a POSIX shell script (bash on macOS and Linux, Git Bash on Windows) unless
its name ends in `.ps1`, and prints its usage with `-h`.

| Script | Recipe | Does |
|---|---|---|
| `install.sh` | `just install` | Build the release binary and install it to `~/.cargo/bin` (or `--root <dir>`) |
| `install.ps1` | | The same on Windows PowerShell |
| `get.sh` | | Download the command-line build for this machine from GitHub Releases, check its SHA-256 and install it to `~/.local/bin` (macOS, Linux) |
| `get.ps1` | | The same on Windows PowerShell, installing to `%LOCALAPPDATA%\Programs\kitx9-sweep` |
| `release.sh` | `just release` | Build every release file locally into `target/dist/<version>` with `SHA256SUMS.txt`: the command line for five targets, the desktop app for macOS, Windows and Linux (in a container). Runs on macOS; publishing stays manual |
| `release-linux-desktop.sh` | | Called by `release.sh` inside a Debian container to build the Linux desktop bundles |
| `demo-home.sh` | `just demo-home` | Create a demo home directory filled with sample caches, for manual tests and screenshots |
| `screenshots.sh` | `just screenshots` | Render the terminal image `agent-pending.png` in `.github/assets/` from real command output on a demo home |
| `screenshots-desktop.sh` | `just screenshots-desktop` | Render the README desktop screenshots in `.github/assets/`: the real UI in headless Chromium, fed with the CLI's JSON for a demo home (see [docs/development/screenshots.md](../docs/development/screenshots.md)) |
| `check-text.sh` | `just check-text` | Fail when a tracked file outside the Vietnamese catalogs contains Vietnamese text |

Scripts never touch your real caches, trash or state directory: anything that runs the binary sets `HOME` (and
the XDG directories) to a throwaway demo directory first.
