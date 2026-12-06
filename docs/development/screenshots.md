# Screenshots

The README shows the desktop app. Two recipes make the images in `.github/assets/`. Both are manual: neither is
part of `just ci` or `just desktop-check`, and nothing downloads a browser in CI.

## Desktop shots: `just screenshots-desktop`

Writes `desktop-scan.png`, `desktop-plan.png`, `desktop-approve.png` and `desktop-runs.png`, plus a `-dark` twin of
each (the README picks one with `<picture>` and `prefers-color-scheme`).

`scripts/screenshots-desktop.sh`:

1. builds the release CLI and creates a demo home with `scripts/demo-home.sh --env`; the real home, caches and
   state directory are never touched;
2. holds one demo cache open with a running process, so the scan shows a locked item that cannot be planned;
3. records the JSON the CLI prints for `scan`, `plan`, `agent apply` (the pending approval, exit 75), `apply`,
   `runs`, `runs show` and `undo`; a human approval is typed through `expect`;
4. replaces the demo path with `~`, and fails if a temporary path is left;
5. builds the Vue UI (`apps/desktop/ui`) and runs `ui/scripts/desktop-shots.mjs`, which opens it in headless
   Chromium (Playwright, a dev dependency of the UI package) with the Tauri IPC answered from that JSON.

The window is 1600x1000 at device scale 1.125, so each PNG is 1800 px wide. The language is English.

Needs `node`, `pnpm` and `expect`. The first run downloads Chromium for Playwright
(`pnpm exec playwright install chromium`, done by the script). The Approve shot is the flow a person sees when
Apply finds the approval gone: the page shows "Waiting for approval" with the code typed in the field.

Look at every PNG before committing: nothing clipped, empty, loading or showing a temporary path.

## Terminal shot: `just screenshots`

Writes `agent-pending.png`, the one terminal image in the README, because agents use the CLI. Needs `freeze`
(charmbracelet).
