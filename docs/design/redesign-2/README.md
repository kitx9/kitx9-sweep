# Redesign 2: native macOS desktop UI

Open `mockups.html` in a browser. Every screen is a live window (click Scan, tick rows, switch to Map, Clean,
Undo). The page has a light/dark/auto switch and a Reduce motion switch. Design only: no app code changes here.

`icons.html` is the contact sheet of the app's own icon set (`apps/desktop/ui/src/components/icons`), light and
dark; `pnpm gen:icons` in `apps/desktop/ui` writes it again after an icon changes.

**Changed after the mockups:** every confirm (Check first, Empty Trash, Full Disk Access) is a dialog centred in
the window, not a sheet attached to the toolbar. It scales from 0.96 and fades in (reduced motion: fade only), Escape
and a click on the scrim close it where that is safe, and focus starts on the primary action (on Cancel when the
action deletes for good).

Owner decisions this follows: end users never see plan or approve (Settings > Developer tools only); Clean moves
to Trash at once with Undo, with one light confirm only when Check-first items are ticked; Results open in List
(Map is the second view); recent projects (inside the minimum age) stay disabled.

## Screens

| Screen | Key changes |
| --- | --- |
| Window shell | Translucent sidebar with window buttons, unified 52px toolbar with title, subtitle and screen actions. Theme and language move to Settings > General. Sidebar shows "Full Disk Access is off" only when it is off. |
| Smart Scan | Disk card, one round Scan button in the middle of the column, a grouped list of what the scan looks at with last-found sizes (replaces the four cards). No duplicate page heading. |
| Scanning | Same layout; the Scan button morphs into the progress ring (one indicator, no extra linear bar). Found size counts up; category rows tick off in place. Stop in the toolbar and `Esc`. |
| Results (List, default) | Projects group first. Collapsible groups with tri-state checkboxes, sticky headers, 44px two-line rows (name + build kind, then risk icon + label + path). Toolbar: Search, Sort, List/Map, Rescan. Details pane always shown, with "Largest inside" for Check-first items. Clean bar with selected total and meter. |
| Map | Item tiles inside group frames. Filled tile = will be cleaned, striped = left out. Double-click zooms with a spring by moving the same tiles. |
| Clean confirm | A centred dialog, only when Check-first items are ticked: "Move 1 item you should check?", item list with Show in Finder, total going with it. Default button Move to Trash, no red. |
| Cleaned | Check-mark draw, count-up of size moved, disk bar with the Trash segment, Undo / Empty Trash… / Done (default). Sidebar stays on Smart Scan. Undo toast for 8 s after Done. |
| History | Sections Today / Yesterday / Earlier, status capsules (In Trash, Emptied, Undone), Undo per row, expandable items. Empty Trash is a normal button with a confirm sheet. |
| Settings | Grouped rows: General (Appearance, Language, Full Disk Access), Project folders and Exclusions with the +/− list bar, Developer tools collapsed. |
| Full Disk Access | Sheet with a picture of the settings row and its switch, steps, waiting state (re-check on focus), granted state that closes itself. |

## Palette

New light and dark values built on macOS system colours, mapped onto the existing `--kx-*` names in
`apps/desktop/ui/src/style.css`, so the swap happens in one place and Tailwind class names stay. Accent follows the
system accent on macOS (default blue `#0066D6` / `#1D6FDB`, tuned so white text on it passes 4.5:1). Risk colour
is on the icon only; label text stays neutral. Every text token is checked at 4.5:1 or better and icons at 3:1;
the page shows old against new with live ratios.

## Motion

Spring curves as CSS `linear()` (no library): `--kx-spring` (response 0.35 s, damping 0.85, 450 ms) for rows,
views, map zoom and popovers; `--kx-spring-sheet` (340 ms) for dialogs; `--kx-spring-bounce` (730 ms) for the
success mark; `--kx-spring-snap` (340 ms) for presses and toggles; count-ups 900 ms ease-out. Reduced motion: no
travel, no springs, no count-up; 120 ms fades.

## Build order

1. Tokens (palette, motion, sizes) and reduced-motion rules. 2. Window shell. Then in any order: Smart Scan +
ScanOrb, Scanning, Results list, Details pane, Clean bar and confirm, Map, Cleaned, History, Settings, Full Disk
Access sheet, and the new en/vi copy. The page lists files and new i18n keys per screen.
