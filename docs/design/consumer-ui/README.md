# Consumer UI redesign (proposal)

A redesign of the desktop app for people who are not developers: scan, look, clean, undo. The agent workflow (plans,
typed approval codes, MCP) stays in the product but moves out of this first screen set; it gets its own design later.

Status: **proposal, not implemented**. Nothing here changes [desktop.md](../desktop.md) until the open decisions below
are settled and that document is updated in the same change as the code.

Interactive canvas: https://claude.ai/artifact/49S35svC8WoHgt4ckPBFak (press Play on a screen to click through).

## Flow

| # | Screen | Canvas file | What it shows |
| --- | --- | --- | --- |
| 1 | Smart Scan | `canvas/Main.dc.html` | Illustration, three lines on what gets cleaned, one round Scan button, free space in the corner. |
| 2 | Scanning | `canvas/Scanning.dc.html` | Continuous progress ring (two states only, round cap, soft glow at the head), percent with the `%` on the same baseline, found size in a badge, one live status line, and the list of places being checked. |
| 3 | Results | `canvas/Scan.dc.html` | Map / List toggle. **Map**: squarified treemap, groups first (Xcode, Node.js, Rust, Python, Logs); click a block to inspect it in the Details pane, double-click or "Look inside" to open a group; breadcrumb back. **List**: one row per item with its paths. Sticky bar: selected size, count, Clean. |
| 4 | Cleaned | `canvas/Done.dc.html` | Check mark, size moved to Trash, free space before and after emptying Trash, Undo and Empty Trash. |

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
* **Icons:** hand-drawn inline line SVGs in the canvas. In the app, use the Lucide equivalents (see below).

## Conflicts with the current rules (decide before implementing)

| Current rule ([desktop.md](../desktop.md), README, threat model) | This design | Suggested resolution |
| --- | --- | --- |
| Approving needs a terminal and a typed code (README "Plan, then a human approves"). | Clean in the app is the approval. | Keep typed-code approval for plans an **agent** makes; treat a plan the user builds and confirms in the app as human-approved. Needs a threat-model and ADR update. |
| Sizes from a scan keep their `~`. | Results and Done show sizes without `~`. | Keep the `~` in the app (`~440 MB`); the design simply dropped it. |
| Trashed bytes are "pending in trash", never "freed". | Done says "Freed 0.9 GB" in the bar legend. | Change the legend to "after emptying Trash"; the heading already says "moved to Trash". |
| No gradients, glows, ring gauges or coloured icon tiles. | Scan button gradient and pulse, progress ring, glow at the ring head, coloured icon circles and treemap blocks. | Decide per element. The ring and the treemap carry data; the button gradient and icon circles are decoration and can go flat. |
| Accent is the System Settings accent on macOS, teal elsewhere. | Fixed system blue. | Map `--blue` in `tokens.css` to the existing `accent` token so the user's accent still wins. |
| Lucide icons only, stroke 1.5 to 1.75. | Inline SVGs, stroke 2. | Use Lucide (`sparkles`, `history`, `settings`, `hammer`, `package`, `cog`, `code`, `file-text`, `folder`). |
| Motion 150 to 220 ms. | Up to 1.6 s for the ring and map. | Allow longer motion only for data drawing in (ring, treemap); keep UI chrome at 150 to 220 ms. |
| Sidebar: Home, Scan, Plan, Approve, Runs, Doctor, Settings. | Smart Scan, History, Settings. | A "simple" mode for this audience, or move Plan, Approve and Doctor under an Advanced or Agents section. |

## Where it lands in the code

* `apps/desktop/ui/src/components/shell/nav.ts`, `AppSidebar.vue`: the shorter sidebar.
* `apps/desktop/ui/src/components/scan/*`: Results Map and List; a new treemap component next to `SegmentedBar`.
* `apps/desktop/ui/src/components/CategorySummary.vue`: replaced by the treemap and the Details pane.
* `apps/desktop/ui/src/style.css`: map the `tokens.css` colours onto existing `--kx-*` tokens rather than adding a
  second palette.
* New pages: Smart Scan (start), Scanning (progress), Cleaned (result with Undo).

## Not designed yet

* First run: asking for Full Disk Access.
* Nothing found to clean.
* History page (past cleans with Undo) and Settings.
* The inline confirmation when a "Check first" item is ticked.
* The agent and MCP view.

## About the files in `canvas/`

They are the canvas's source, kept for reference while implementing. They do not open on their own in a browser
(they need the canvas runtime); use the link above to see them working. The numbers in them come from the sample scan
in the README screenshots, not from a live machine.
