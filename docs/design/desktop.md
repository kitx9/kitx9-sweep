# Desktop design system

The desktop app (`apps/desktop/ui`) is for people who are not developers: scan, look, clean, undo. It should feel
like a calm, precise tool they can trust, and like a native app on the system it runs on: quiet chrome, the system font, the system accent where the OS gives one, short
eased motion. These rules apply to every page and component. When a page needs something this document does not cover, add it here in
the same change.

## Principles

* **Calm.** Neutral surfaces, one accent, generous whitespace. No gradients, glows, coloured icon tiles or pulse on
  buttons. Two gauges carry data and stay: the progress ring and the treemap. No marketing words and no fake urgency.
* **Honest.** Never show a number the engine did not give. Sizes from a scan are estimates and keep their `~`.
  Trashed bytes are "moved to Trash" or "pending in Trash", never "freed". When a value is unknown, say so (for example "Disk access not
  checked") rather than guessing.
* **Colour carries meaning, never alone.** Every coloured state also has text (a badge label, a legend entry, an
  `aria-label`).
* **Native per OS, never forced.** The look adapts to each system (see "Per-OS rules"); macOS chrome is never drawn
  on Windows or Linux.

## Per-OS rules

The backend reports the window through the `window_look` command (`apps/desktop/src-tauri/src/chrome.rs`):
`{ os: "macos" | "windows" | "linux", translucent: bool }`. `composables/useWindowLook.ts` writes it to
`<html data-os="..." data-translucent>` (a first guess from the user agent is painted before the app mounts, opaque).
CSS reads only these attributes; the `mac:` Tailwind variant matches `data-os="macos"`.

| | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Window config | `tauri.macos.conf.json`: `titleBarStyle: "Overlay"`, `hiddenTitle`, `trafficLightPosition` (18, 28), `transparent`, window effect `sidebar` following the window's active state | `tauri.windows.conf.json`: `transparent`; Mica applied in `chrome.rs` | `tauri.conf.json`: plain opaque window |
| Title bar | None: the traffic lights sit in the sidebar's top-left, in line with the toolbar title | Standard system title bar and buttons | Standard system title bar |
| Sidebar | Translucent (`data-translucent`): the system sidebar material shows through | Mica on Windows 11 (`translucent: true`); solid `sidebar` colour on Windows 10, where Mica fails | Solid `sidebar` colour |
| Accent | The System Settings accent (`-apple-system-control-accent`, a little darker, tints mixed with `color-mix`) | Blue | Blue |
| Dialogs | Centred in the window over a light scrim | Centred in the window | Centred in the window |

* The content column (toolbar, page, inspector) is always opaque `bg`. Only `<html>` (`window`) and the sidebar turn
  transparent, and only with `data-translucent`.
* `tauri.conf.json` sets `macOSPrivateApi: true` (with the `macos-private-api` feature of `tauri`): a transparent
  webview on macOS needs it. The app is not meant for the Mac App Store.
* Window effects code lives only in `chrome.rs`, behind `cfg(target_os)`, and compiles for all three targets.
* The toolbar and the sidebar's top strip carry `data-tauri-drag-region` (permission
  `core:window:allow-start-dragging`; double-click zooms through `core:window:allow-internal-toggle-maximize`).
* `shell/AppWindow.vue` is the frame: the sidebar, then the content column under one 52 px toolbar with a `#title`
  slot (title and one short subtitle line) and an `#actions` slot. A screen sets the toolbar text with
  `useToolbarText()` and puts its buttons there with `shell/ToolbarActions.vue`; the screen itself has no second
  heading. The sidebar footer shows `PermissionChip` only while Full Disk Access is off; it reopens the sheet.
* The theme control (Settings > General) also tells the window (`core:window:allow-set-theme`, `null` for System), so the traffic lights,
  title bar and the sidebar material match a forced light or dark choice.
* The headless screenshot page cannot show a window material: `scripts/desktop-shots.mjs` reports
  `{ os: "macos", translucent: false }`, so the images show the macOS layout with the solid sidebar colour.

## Tokens

All tokens live in `apps/desktop/ui/src/style.css`. Each is a CSS variable (`--kx-*`) defined once for light
(`:root`) and once for dark (`:root[data-theme='dark']`), and exposed to Tailwind 4 through `@theme`. A few are
overridden per OS (`data-os`, `data-translucent`, see above). The default
Tailwind palette is switched off (`--color-*: initial`), so `bg-slate-100`, `text-white` or a hex value produce no
CSS. Pages use the token utilities only.

### Colour

| Token (utility suffix) | Use |
| --- | --- |
| `bg` | Content area and toolbar, behind grouped boxes (`bg-bg`). Plain system greys, no tint. |
| `surface` | Grouped boxes (cards), tiles, the inspector, sheets. |
| `surface-2` | Subtle fill: table headers, row hover, inset panels, the track of a bar. |
| `surface-3` | Stronger fill: tracks, chips, segmented controls, neutral badges. |
| `sheet` | The body of a sheet. |
| `line` | Borders and dividers. |
| `line-strong` | Input and dashed empty-state borders. |
| `text` | Primary text (`text-text`). |
| `muted` | Secondary text: subtitles, labels, table headers. |
| `subtle` | Quietest text that still passes AA: hints, footnotes, group labels. Not for text on `surface-3`. |
| `window`, `sidebar` | What `<html>` and the source list paint; both `transparent` with `data-translucent`, else a solid fallback. |
| `sidebar-hover`, `sidebar-active` | Source-list row hover and selection pill: neutral and translucent, so they work over a material. |
| `toolbar` | The unified toolbar row. |
| `control`, `control-hover`, `control-line` | Push buttons, unchecked checkboxes. |
| `seg-on` | The selected part of a segmented control. |
| `field`, `field-line` | Text fields (inset look). |
| `knob` | The switch knob. |
| `focus` | The focus ring: the accent at about half opacity, 3 px. |
| `accent` | The system accent on macOS, else blue. Fills: the primary button, selection, checkboxes. |
| `accent-fg` | Text on an `accent` fill. |
| `accent-soft` | Accent tint: selected rows and chips. |
| `accent-strong` | The accent as text or a small icon: links, text on `accent-soft`. `text-accent` resolves to it too. |
| `accent-hover`, `accent-line` | Primary button hover; accent-tinted borders. |
| `pending`, `pending-soft`, `pending-line`, `pending-solid` | Amber. **Only** "pending in trash" and "waiting for approval". |
| `danger`, `danger-soft`, `danger-line` | Red text, tint and border. **Only** destructive actions (purge, cannot be undone) and errors. |
| `danger-solid`, `danger-hover`, `danger-fg` | Fill, hover and text of the danger button. |
| `ok`, `ok-soft`, `ok-line`, `ok-solid` | Green. Finished well: applied, purge complete, permission granted. |
| `risk-regenerable`, `risk-redownload`, `risk-user-data`, `risk-protected` (+ `-soft`) | Risk: green, teal, orange and grey **on the icon only**; the label stays neutral. `-soft` is the pill behind it. |
| `fill-muted`, `fill-free` | SegmentedBar: space in use that the app does not touch; free space. |
| `chart-1` … `chart-5` | SegmentedBar series for a breakdown by category, in order. |
| `indigo`, `green`, `orange`, `pink`, `purple`, `teal`, `gray` (+ `-fg`) | Data colours: the macOS system colours, light and dark. `-fg` is the text on a solid block: dark on orange and teal, white on the others. |
| `--kx-map-blue` … `--kx-map-gray` (+ `-fg`) | The Results map blocks (`Treemap.vue`), including `--kx-map-indigo`. Plain CSS variables, not utilities: aliases of the data colours above; blue is the fixed system blue, not the accent. A tinted tile is the colour mixed 38% into `surface`, with `text` labels. |
| `scrim` | Backdrop behind a modal dialog. |

The values come from `docs/design/redesign-2/`. Every text token passes WCAG AA (4.5:1) on `bg`, `surface` and
`surface-2`, and every `*-soft` pair passes on its tint, in both themes; risk icons pass 3:1.
`src/style.test.ts` checks this from the values in `style.css`: add new pairs to it.

The default accent is `#0066d6` light and `#1d6fdb` dark, both with white `accent-fg`. With the macOS system accent,
the fill is the user's colour mixed with a little black, and `accent-soft`, `accent-strong`, `accent-line` and `focus`
are mixed from it; their contrast then follows the colour the user picked, as in every native app.

The consumer UI design (`docs/design/consumer-ui/tokens.css`) uses these tokens under other names: `--bg` is `bg`,
`--side` `sidebar`, `--bar` `toolbar`, `--card` `surface`, `--line` `line`, `--fill` `surface-2` (`sidebar-hover` on a
sidebar row), `--sel` `sidebar-active` in the sidebar and `surface-3` in the page, `--label` `text`, `--label2` `muted`
and `--blue` `accent`. Where the design's grey is a little lighter or darker than the token, the token wins: its text
still passes AA.

### Type

The font is the system UI stack (`font-sans`: SF Pro through `-apple-system` on macOS, Segoe UI on Windows, the
desktop's font on Linux); `font-mono` (SF Mono, Cascadia Mono or the platform mono) is only for paths, hashes, run ids
and the confirmation code. Every number uses tabular figures: the body sets `font-variant-numeric: tabular-nums`, so sizes, counts and
times line up without extra classes.

| Utility | Size / line | Use |
| --- | --- | --- |
| `text-title` | 20 / 26 px | Page title when a page is shown without the shell. |
| `text-figure` | 24 / 28 px | Large sizes: the value in a `StatTile`, Details, Cleaned. |
| `text-section` | 15 / 20 px | The toolbar title (the page's `h1`), sheet titles, empty-state titles. |
| `text-body` | 13 / 18 px | Body text, buttons, sidebar rows, grouped-box headings (the default). |
| `text-caption` | 11 / 14 px | Labels, legends, badges, table headers. |

The stock `text-xs`, `text-sm` and `text-base` map onto the same scale (11, 13, 15 px). Weights: 600 for titles and
figures, 500 for labels and buttons, 400 otherwise.

### Radius, shadow, spacing

* `rounded-card` (10 px) for grouped boxes, tiles, panels and sheets; `rounded-control` (6 px) for buttons, inputs and
  sidebar rows; `rounded-full` for badges, dots, bars and the switch.
* Grouped boxes have no shadow (`shadow-card` is `none`), only a hairline `line` border. `shadow-control` is the
  barely-there shadow under push buttons and the segmented thumb; `shadow-overlay` is for sheets only.
* Spacing uses the 4 px Tailwind scale plus named spaces: `p-page` (20 px around a page), `p-card` / `px-card`
  (16 px inside a box), `w-sidebar` (200 px), `h-toolbar` (52 px, the macOS unified toolbar), `w-inspector`
  (260 px). Prefer `gap-6` between page sections and `gap-3`/`gap-4` inside a box.

## Motion

Springs are CSS `linear()` curves, so no library is needed; where `linear()` is unknown they fall back to an
ease-out. Each has its own duration. Use the utilities (`ease-spring duration-spring`) or the variables
(`var(--kx-spring)`, `var(--kx-duration-spring)`).

| Curve | Duration | Use |
| --- | --- | --- |
| `ease-spring` | `duration-spring`, 450 ms | Row insert and remove, view switch, map zoom, popovers. |
| `ease-spring-sheet` | `duration-sheet`, 340 ms | A dialog growing into place (scale 0.96 to 1, fading in). It leaves with `ease-in duration-sheet-leave` (180 ms). |
| `ease-spring-bounce` | `duration-bounce`, 730 ms | The success mark settling. |
| `ease-spring-snap` | `duration-snap`, 340 ms | Press, checkbox, switch knob. |
| `ease-out` | `duration-draw`, 600 ms | Disk bar segments, a check path drawing. |

Count-ups run in script (`--kx-duration-count`, 900 ms, ease-out). Hover and selection colours change in about
150 ms (`ease-native`). A block of content rises into place with the `kx-rise` class; a stagger sets
`animation-delay` inline.

Under `prefers-reduced-motion: reduce` there is no travel, no spring and no count-up: only opacity eases (120 ms),
everything else changes at once. Script that animates must check the same query.

## Theme

`composables/useTheme.ts` owns the theme; dark mode follows the system by default. Settings > General offers System,
Light and Dark (`settings/ThemeControl.vue`). The choice is stored in `localStorage` under `kitx9-sweep.theme` (every
access is wrapped in `try/catch`; without storage the choice lasts for the session). System follows
`prefers-color-scheme` live. The resolved theme is written to `<html data-theme="light|dark">` and `color-scheme`
before the app mounts, so there is no flash, and the choice is passed to the native window (`setTheme`). Tailwind's
`dark:` variant follows `data-theme`, but with tokens a page should almost never need it.

## Shell

* **Sidebar** (`components/shell/AppSidebar.vue`, 200 px): a source list. A toolbar-high strip on top (the traffic
  lights on macOS; the app name elsewhere), then two groups defined in `components/shell/nav.ts`: Clean up (Smart
  Scan `/`, History `/history`) and App (Settings `/settings`). Smart Scan stays current on its steps, `/scanning`,
  `/results` and `/cleaned`. Rows are 28 px high with 13 px text and a 16 px line icon in the accent; the current row
  has a rounded `sidebar-active` pill, hover a `sidebar-hover` fill. The footer shows `PermissionChip` only while Full
  Disk Access is off.
* **Pages** (`router.ts`): the consumer flow is `/` (Smart Scan), `/scanning`, `/results` and `/cleaned`, then
  `/history` and `/settings`. The developer and agent pages live under `/advanced/` (`scan`, `plan`, `approve`, `runs`,
  `doctor`) and are linked from Settings > Developer tools (`ADVANCED_ITEMS` in `nav.ts`): a disclosure that is closed
  by default and says who it is for. The auto-approve settings load from the engine the first time it opens and stay
  mounted when it closes again. The tray opens Approve by its path, `/advanced/approve`.
* **Toolbar** (`components/shell/AppWindow.vue`, 52 px): the unified toolbar, in line with the traffic lights. The
  title and one short subtitle line on the left, then the screen's actions. Empty parts drag the window. `PageHeader`
  and `ToolbarActions` teleport into it (`composables/useToolbar.ts`); a page mounted without the shell (tests) shows
  its own title and actions.
* **Inspector**: detail panes sit beside the list as a 260 px pane with a hairline edge, not over it.
* **Language**: Settings > General changes the UI language at once and remembers it under `kitx9-sweep.lang`.
  Text the backend renders (reasons, errors, tray) still follows the configured language.

## Icons

Every icon is the app's own drawing: no icon library and nobody else's marks. They live in `components/icons/`
(`icons.ts` holds the path data, `<Icon name="…" :size="16" />` renders them) on a 24 px grid with round caps and
joins in `currentColor`; the stroke is 1.5 at 24 px and a little heavier at small sizes. Each rule group has one
(`categories.ts`). Icons are hidden from screen readers unless given a `title`. `pnpm gen:icons` writes the contact
sheet `redesign-2/icons.html`, and `pnpm check:icons` fails when it is stale. No filled or coloured icon backgrounds.

## Components

Shared components live in `components/ui/` and are the only place a page gets a button, card, badge or bar from.
Their prop types are in `components/ui/types.ts`.

| Component | Props and slots | Rules |
| --- | --- | --- |
| `PageHeader` | `title`, `subtitle?`; slot `actions` | Top of every page. In the shell the actions move into the toolbar. At most one primary button in `actions`. |
| `Card` | `title?`, `subtitle?`, `flush?`; slots default, `actions` | An inset grouped box: the heading (13 px semibold) and actions sit above a `rounded-card` box with a hairline border. `flush` for lists and tables that run edge to edge: rows then carry `px-card` and are split by `divide-line` hairlines (Doctor checks and environment, the page links under Settings > Advanced, the Settings options: label on the left, switch or pop-up menu on the right). |
| `StatTile` | `label`, `value`, `hint?`, `tone?` (`default`, `accent`, `pending`, `danger`); slot `action` | `value` arrives formatted, with its `~` when estimated. Tone colours the value only. |
| `SegmentedBar` | `segments` (`key`, `label`, `bytes`, `tone`, `estimate?`), `total`, `label?`, `showTotal?` | Widths are each segment's share of `total` (or of the sum, if larger). Space no segment covers stays an unlabelled track. The bar is `role="img"` with every value in its `aria-label`; the legend repeats them visually. Tones: `muted`, `accent`, `pending`, `free` (plus `danger`, `ok`, `chart-1..5`). |
| `Button` | `variant?` (`primary`, `secondary`, `danger`, `ghost`), `size?` (`sm` 24 px, `md` 28 px), `loading?`, `disabled?`, `type?`; emits `click` | A native push button: flat fill (no gradient), hairline edge, `shadow-control`, slightly darker while pressed. One `primary` per screen. `danger` only for destructive actions. `loading` shows a spinner and blocks clicks. |
| `Badge` | `tone` (`neutral`, `accent`, `pending`, `danger`, `ok`, `risk-*`); slot default | Short status words only. `RiskBadge` and `PlanStatusChip` are built on it. |
| `EmptyState` | `title`, `body?`, `icon?`; slot `action` | Centred quiet text, no box. Say what will appear and how to get there. |
| `SegmentedControl` | `options`, `modelValue`, `label`, `iconOnly?` | A radio group: arrow keys move the selection. A `surface-3` track with a raised `control` thumb. `iconOnly` hides the labels and uses them as tooltip and accessible name (the theme control). |
| `Switch` | `modelValue`, `label?`, `disabled?`; emits `update:modelValue` | An on/off toggle (`role="switch"`): accent track when on, a sliding knob. Name it with `label` or a `<label for>`. |
| `Sheet` | `title`, `dismissible?`; slots default, `actions`; emits `close` | Every confirmation. A modal dialog in the middle of the window, named by its title; focus moves in (the button marked `data-autofocus`, else a text field, else the primary button; a destructive sheet starts on Cancel) and back to the opener on close; removing it fades it away; Tab stays inside; Escape and a click outside close it unless `dismissible` is false (while the action runs). Escape never reaches what is behind it. |

Form controls without a component: checkboxes are styled globally (14 px, accent fill and a check mark when checked
or indeterminate); text fields use the `kx-field` class (inset look, accent focus ring) and pop-up menus (`select`)
the `kx-select` class.

`StateBlock` (loading, error, empty) stays for page states that need a retry; its error variant uses the `danger`
tokens.

## Consumer flow

The main flow, for people who are not developers, has no plan, approval or hash words. Each step is a view in
`components/<step>/`, routed directly from `router.ts`; the flow's state (phase, scan progress, items, the ticked
ids, the selected item, disk space, the clean result) lives in `composables/useCleanFlow.ts`, one instance for the
app. The window toolbar names the step; the screens have no second heading.

1. **Smart Scan** (`/`, `smartscan/SmartScanView`): one column with the disk card, the round Scan button and a grouped
   list of what a scan looks at, with the sizes the last scan found. The toolbar says when that was. Command-R scans.
   "See last results" appears while results are still in the flow.
2. **Scanning** (`/scanning`, `scanning/ScanningView`): the Smart Scan column in place (`smartscan/ScanColumn`), where
   the Scan button turns into the progress ring (`smartscan/ScanOrb`) with the size found counting up inside it and
   on the disk bar. `scan_stream` reports each place checked with its category; `scanning/scanRows.ts` folds them into
   the rows Smart Scan lists, each ticked once all its places are done. A line under the ring names the folder being
   read. Stop (toolbar or `Esc`) saves nothing and offers "See last results" and "Scan again"; a finished scan holds
   for 700 ms before Results opens, and one that finds nothing stays here with an empty state.
3. **Results** (`/results`, `pages/ResultsPage` around `results/ResultsView`): the toolbar says how much was found
   and when, with Search, Sort, a List/Map `SegmentedControl` and Scan again. It opens on the **List**; the Map is the
   second view. Both share one selection and the same ticks, and both have the Clean bar under them.
   * **List** (`results/ResultsList`, Command-1): collapsible groups, Projects first, with tri-state boxes and sticky
     headers. Each 44 px row has the name (a project's name and build folder), then the risk icon and label, the path
     and when it was last used, or why the scan left it out. "Check first" items (`user_data`) start unticked; recent
     projects are left unticked; locked items say why and cannot be ticked.
   * **Map** (`results/ResultsMap`, Command-2): `scan/Treemap` and `scan/DetailsPane` side by side. `results/mapNodes.ts` builds
     the tree from the flow's items: one frame per tool group, largest first, with one tile per item inside it, sized
     by space (`scan/treemapLayout.ts` on top of `scan/squarify.ts`). A group has one colour (Projects indigo, Xcode
     blue, Node.js green, Rust orange, Python teal, Browser purple, the others grey). A filled tile will be cleaned; a
     striped one is left out. A tile names itself from 70 × 34 px; smaller ones have a tooltip. Click selects a tile or
     a group for the Details pane, and the pane previews whatever the pointer moves over until it leaves the map.
     Double-click, Enter or "Look inside" zooms into a group: the same elements glide to their new places on
     `--kx-spring` (instantly with reduced motion) while the other groups leave past the edges; the breadcrumb or
     Escape goes back. Including or leaving out happens with the Details pane checkbox, through
     `useCleanFlow().setIncluded` (on a group it ticks every item that is not locked). Items that need a terminal or
     that the engine will not plan are locked.
   * **Details** (`scan/DetailsPane`): a 260 px inspector beside the list and the map, always there. For one item:
     name and group, size, whether it comes back, what removing it costs, the facts (last used, project, path, rule),
     "Show in Finder" and "Include in clean". A "Check first" folder also lists its five largest files and folders
     (`scan/LargestInside`), each with its own reveal button. For a group: how much of it is ticked and a row per risk
     level (`scan/GroupSummary`). With nothing selected it says what to do. The list comes from the `largest_inside`
     command, which answers only for a "Check first" item of the latest scan; the walk (`usecases/inside.rs` in the
     engine) is read-only, never follows a link, leaves out everything protected or excluded, and stops after 100,000
     entries or 1.5 s, saying that the sizes are then "at least".
   * `CleanBar` shows the ticked size and count, with a meter of ticked against found; Clean is also Cmd+Backspace.
     With only safe items ticked it cleans at once. When a "Check first" item is ticked, `CleanConfirmSheet` (a
     `Sheet`) asks once: it lists those items with "Show in Finder", says what else goes with them, and Move to Trash
     is the default button. While the clean runs the bar fills as `clean_selected` reports each item, the moved rows
     (or Map tiles) leave one after another, and Cleaned opens. Pressing Clean (or Move to Trash) is the human approval
     for a plan built in the app
     ([ADR 0011](../adr/0011-in-app-confirmation.md)): `clean_selected` approves and applies it in one step, and takes
     `confirmedCheckFirst` as the consent for "Check first" items. Plans made by an agent (CLI, MCP) still need the
     typed code.
4. **Cleaned** (`/cleaned`, `cleaned/CleanedView`): a check mark that draws itself (`SuccessMark`), the size moved to
   Trash counting up, one disk bar with the striped Trash segment ("before → after available"), then Undo, Empty
   Trash… (after a confirmation sheet) and Done, the default button. "N items moved to Trash" opens the list in place;
   items the clean left alone are listed with why. Undo (also Command-Z) restores the run and goes back to Results,
   where the rows slide in again and a toast says what came back. Done resets the flow and returns to Smart Scan; on
   every other screen `cleaned/UndoToast` then offers Undo for 8 seconds, and History keeps it until the Trash is
   emptied. Under reduced motion all of this is static. Trash plus Undo is the safety net.

**History** (`/history`, `history/HistoryView`) lists past cleans under Today, Yesterday and Earlier: how much was
moved to Trash, how many items, where it came from (in the app, an agent, the auto-approve policy) and a status (In
Trash, Restored, Emptied, Failed), with Undo per run. Rows open in place to their items. Empty Trash asks first.
Hashes and run ids stay under "Technical details".

**Settings** (`/settings`) is a grouped form: General (appearance, language, Full Disk Access), Project folders and
Exclusions as lists with a +/− bar, then **Developer tools**, closed by default: the developer and agent pages (Scan,
Plan, Approve, Runs, Doctor under `/advanced/*`) and the auto-approve policy.

**Sizes.** Every screen formats sizes with `formatSize` in `src/format.ts`: decimal units as Finder shows them, three
significant digits, no trailing zeros (842 MiB reads `883 MB`). Sizes from a scan use `formatEstimate`, which adds the
`~`. No other size formatter exists.

`flow.test.ts` walks the whole flow with the Tauri commands mocked.

## Writing

* Every user-facing string goes through an i18n key in `src/i18n/en.json` and `vi.json` (real Vietnamese), or the
  generated shared catalog for domain labels.
* Sentence case. Plain words: "Pending in trash", "Waiting for approval", "Cannot be undone".
* Say what happens, not how good it is.
