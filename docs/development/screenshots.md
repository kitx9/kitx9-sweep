# Screenshots

The README shows the desktop app. Two recipes make the images in `.github/assets/`. Both are manual: neither is
part of `just ci` or `just desktop-check`, and nothing downloads a browser in CI.

## Desktop shots: `just screenshots-desktop`

Writes `desktop-smart-scan.png`, `desktop-scanning.png`, `desktop-results-map.png`, `desktop-results-list.png`,
`desktop-clean-confirm.png`, `desktop-cleaned.png`, `desktop-history.png`, `desktop-settings.png` and
`desktop-doctor.png`, plus a `-dark` twin of each (the README picks one with `<picture>` and `prefers-color-scheme`).

`scripts/screenshots-desktop.sh`:

1. builds the Vue UI (`apps/desktop/ui`);
2. runs `ui/scripts/desktop-shots.mjs`, which opens the built UI in headless Chromium (Playwright, a dev dependency of
   the UI package) with the Tauri IPC answered from fixed demo data (several GB across Projects, Xcode, Node.js, Rust,
   Python, AI coding assistants and Logs, including Check first items, one Terminal-locked item and one recently used
   project).

The window is 1280x860 at device scale 1.5, so each PNG is 1920x1290 px. The language is English. The real home is
never touched.

Needs `node` and `pnpm`. The first run downloads Chromium for Playwright (`pnpm exec playwright install chromium`,
done by the script).

Look at every PNG before committing: nothing clipped, empty, loading or showing a temporary path.

`docs/design/consumer-ui/screenshots/` holds copies of four of these shots, in both themes, under shorter names. Copy
them again after a re-render:

```sh
for t in light dark; do
  s=""; [ "$t" = dark ] && s="-dark"
  for p in smart-scan:smart-scan scanning:scanning results-list:results cleaned:cleaned; do
    cp ".github/assets/desktop-${p%:*}$s.png" "docs/design/consumer-ui/screenshots/${p#*:}-$t.png"
  done
done
```

## Terminal shot: `just screenshots`

Writes `agent-pending.png`, the one terminal image in the README, because agents use the CLI. Needs `freeze`
(charmbracelet).
