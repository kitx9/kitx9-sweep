# Scripts

Helper scripts for development. Everyday tasks go through the [`justfile`](../justfile); these scripts are what
some of its recipes call. Each one is a POSIX shell script (bash on macOS and Linux, Git Bash on Windows) unless
its name ends in `.ps1`, and prints its usage with `-h`.

| Script | Recipe | Does |
|---|---|---|
| `install.sh` | `just install` | Build the release binary and install it to `~/.cargo/bin` (or `--root <dir>`) |
| `install.ps1` | | The same on Windows PowerShell |
| `demo-home.sh` | `just demo-home` | Create a demo home directory filled with sample caches, for manual tests and screenshots |
| `screenshots.sh` | `just screenshots` | Render the README screenshots in `.github/assets/` from real command output on a demo home |
| `check-text.sh` | `just check-text` | Fail when a tracked file outside the Vietnamese catalogs contains Vietnamese text |

Scripts never touch your real caches, trash or state directory: anything that runs the binary sets `HOME` (and
the XDG directories) to a throwaway demo directory first.
