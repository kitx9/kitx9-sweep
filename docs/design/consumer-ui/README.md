# Consumer UI redesign

A redesign of the desktop app for people who are not developers: scan, look, clean, undo. The agent workflow (plans,
typed approval codes, MCP) stays in the product but moves out of this first screen set; it gets its own design later.

Status: **implemented** in `apps/desktop/ui` (the wave that ended with the flow wired together). The rules of the app
live in [desktop.md](../desktop.md), "Consumer flow"; this folder stays the visual reference. The open decisions
below were settled as follows:

* **Clean in the app is the approval** for a plan the user builds and confirms in the GUI
  ([ADR 0011](../../adr/0011-in-app-confirmation.md)): `clean_selected` approves with `method: gui_confirm` and
  applies in one step. Plans made by an agent (CLI, MCP) still need the typed code. Trash plus Undo is the safety net.
* **Flat decoration.** The progress ring and the treemap stay because they carry data; the Scan button has a flat
  accent fill with no gradient or pulse, the ring has no glow, icons sit on no coloured tiles. The accent is the
  system accent token (`--kx-map-blue` is the accent). Lucide icons, stroke 1.5 to 1.75. UI chrome motion stays at
  150 to 220 ms; only the ring and the treemap draw in longer.
* **`~` kept.** Sizes from a scan show `~` (`~883 MB`); trashed bytes are "moved to Trash" or "pending in Trash",
  never "freed". Sizes are decimal, as Finder shows them, everywhere in the app.
* **Sidebar:** Smart Scan, History, Settings. Plan, Approve, Runs, Doctor and the auto-approve policy moved under
  Settings > Advanced, closed by default.

The table "Conflicts with the current rules" below records the questions as they stood before implementation.

## See it

* **Screenshots:** `screenshots/<screen>-light.png` and `-dark.png`, below. They show the app as implemented, with
  fixed demo data.
* **Clickable prototype:** open `prototype/index.html` in a browser (plain HTML, CSS and JS, no build step, no
  network). The pages follow the system theme; add `?theme=light` or `?theme=dark` to force one. It works straight
  from `file://`; to serve it instead, run `python3 -m http.server -d docs/design/consumer-ui` and open
  `http://127.0.0.1:8000/prototype/`.

The prototype is the design as first proposed; the screenshots follow the app, which has since gained the disk card,
the Project builds card and Projects group, risk labels and the Clean up / App sidebar groups (see
"Retaking screenshots").

| Smart Scan | Scanning |
| --- | --- |
| ![Smart Scan, light: sidebar groups Clean up and App, the disk card, four cards with Project builds marked New, and the Scan button](screenshots/smart-scan-light.png) | ![Scanning, light: progress ring, size found so far and the places being checked, including project folders](screenshots/scanning-light.png) |
| ![Smart Scan, dark: sidebar groups Clean up and App, the disk card, four cards with Project builds marked New, and the Scan button](screenshots/smart-scan-dark.png) | ![Scanning, dark: progress ring, size found so far and the places being checked, including project folders](screenshots/scanning-dark.png) |

| Results (map) | Cleaned |
| --- | --- |
| ![Results map, light: one block per group including Projects, a Details pane and the Clean bar](screenshots/results-light.png) | ![Cleaned, light: size moved to Trash, free space after emptying it, Undo and Empty Trash](screenshots/cleaned-light.png) |
| ![Results map, dark: one block per group including Projects, a Details pane and the Clean bar](screenshots/results-dark.png) | ![Cleaned, dark: size moved to Trash, free space after emptying it, Undo and Empty Trash](screenshots/cleaned-dark.png) |

## Flow

| # | Screen | Prototype | What it shows |
| --- | --- | --- | --- |
| 1 | Smart Scan | `prototype/smart-scan.html` | Illustration, three lines on what gets cleaned, one round Scan button, free space in the corner. |
| 2 | Scanning | `prototype/scanning.html` | Continuous progress ring (two states only, round cap, soft glow at the head), percent with the `%` on the same baseline, found size in a badge, one live status line, and the list of places being checked. |
| 3 | Results | `prototype/results.html` | Map / List toggle. **Map**: squarified treemap, groups first (Xcode, Node.js, Rust, Python, Logs); click a block to inspect it in the Details pane, double-click or "Look inside" to open a group; breadcrumb back. **List**: one row per item with its paths. Sticky bar: selected size, count, Clean. |
| 4 | Cleaned | `prototype/cleaned.html` | Check mark, size moved to Trash, free space before and after emptying Trash, Undo and Empty Trash. |

Sidebar: Smart Scan, History, Settings. Nothing else for this audience.

## Decisions taken in the design

* **No plan, approve or hash words for this audience.** Pressing Clean is the human's consent; Trash plus Undo is the
  safety net. Items whose loss costs the user something (Xcode archives) start unticked and say "Check first".
* **Plain-language items.** "Xcode build files: rebuilds automatically the next time you build", not rule ids. Paths
  are one click away (Details pane, List view), never the headline.
* **macOS system colours**, light and dark following the system: blue, green, orange, pink, purple, teal, grey
  (see `tokens.css`). Text on orange and teal blocks is dark for contrast.
* **Sizes in decimal MB/GB**, as Finder shows them (842 MiB is shown as 883 MB).
* **Map interaction:** click inspects, it does not toggle; including or leaving out an item happens with the checkbox
  in the Details pane, and left-out blocks fade. Very small items get a minimum block (about 2 % of the area) so they
  stay clickable; their label keeps the real size.
* **Motion:** content rises in, the Scan button pulses, the progress ring draws in, treemap blocks stagger in and
  move smoothly when a group opens. Everything stops under `prefers-reduced-motion`.
* **Icons:** hand-drawn inline line SVGs in the prototype. In the app, use the Lucide equivalents (see below).

## Conflicts with the current rules (settled, see Status)

| Current rule ([desktop.md](../desktop.md), README, threat model) | This design | Suggested resolution |
| --- | --- | --- |
| Approving needs a terminal and a typed code (README "Plan, then a human approves"). | Clean in the app is the approval. | Keep typed-code approval for plans an **agent** makes; treat a plan the user builds and confirms in the app as human-approved. Needs a threat-model and ADR update. |
| Sizes from a scan keep their `~`. | Results and Done show sizes without `~`. | Keep the `~` in the app (`~440 MB`); the design simply dropped it. |
| Trashed bytes are "pending in trash", never "freed". | Cleaned says "moved to Trash" and "Free after emptying". | Already aligned in the prototype; keep this wording. |
| No gradients, glows, ring gauges or coloured icon tiles. | Scan button gradient and pulse, progress ring, glow at the ring head, coloured icon circles and treemap blocks. | Decide per element. The ring and the treemap carry data; the button gradient and icon circles are decoration and can go flat. |
| Accent is the System Settings accent on macOS, teal elsewhere. | Fixed system blue. | Map `--blue` in `tokens.css` to the existing `accent` token so the user's accent still wins. |
| Lucide icons only, stroke 1.5 to 1.75. | Inline SVGs, stroke 2. | Use Lucide (`sparkles`, `history`, `settings`, `hammer`, `package`, `cog`, `code`, `file-text`, `folder`). |
| Motion 150 to 220 ms. | Up to 1.6 s for the ring and map. | Allow longer motion only for data drawing in (ring, treemap); keep UI chrome at 150 to 220 ms. |
| Sidebar: Home, Scan, Plan, Approve, Runs, Doctor, Settings. | Smart Scan, History, Settings. | A "simple" mode for this audience, or move Plan, Approve and Doctor under an Advanced or Agents section. |

## Where it landed in the code

* `apps/desktop/ui/src/components/shell/nav.ts`, `AppSidebar.vue`: the shorter sidebar; Settings > Advanced.
* `apps/desktop/ui/src/components/smartscan/`, `scanning/`, `results/`, `cleaned/`, `history/`: one view per screen,
  routed from `router.ts`; shared flow state in `composables/useCleanFlow.ts`.
* `apps/desktop/ui/src/components/scan/Treemap.vue`, `DetailsPane.vue`, `squarify.ts`: the Map, fed by
  `components/results/mapNodes.ts`.
* `apps/desktop/ui/src/style.css`: the `tokens.css` colours mapped onto the existing `--kx-*` tokens, plus the
  `--kx-map-*` aliases for the treemap.
* `apps/desktop/ui/src/format.ts`: `formatSize` and `formatEstimate`, the one size format of the app.
* `apps/desktop/ui/src/components/onboarding/FullDiskAccessSheet.vue`, `composables/useFullDiskAccessPrompt.ts`: the
  first-run Full Disk Access sheet (macOS only, shown once while access is denied, "Not now" remembered). The design is
  section 5 of `docs/design/improve-1/`; the `full_disk_access` and `open_full_disk_access_settings` commands back it.

## Not designed yet

* The agent and MCP view.

Built without a prototype screen, following desktop.md: nothing found to clean (an empty state on Scanning), the
History page, Settings (its developer section is now called Developer tools), and the confirmation when a "Check first" item is ticked.

## Files

* `tokens.css`: colours (light and dark) and shared keyframes. Used by the prototype.
* `prototype/app.css`, `prototype/app.js`: layout, motion, the sidebar and the theme switch shared by the pages.
* `prototype/results.html`: the treemap (`squarify`), the Details pane and selection logic, in plain JS; the logic to
  port to Vue.
* `screenshots/`: 1920 × 1290 captures of four app screens in both themes.

The numbers in the screenshots are the demo data of the repository README screenshots, not from a live machine.

## Retaking screenshots

The images are copies of the README shots. Run `just screenshots-desktop`, then copy them here as described in
[docs/development/screenshots.md](../../development/screenshots.md).
