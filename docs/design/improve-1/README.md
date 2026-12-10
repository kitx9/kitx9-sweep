# Wave improve-1: UI mockups

Open `mockups.html` in a browser (light/dark switch at the top). It covers:

1. Smart Scan home: `DiskSpaceCard`, four highlight cards (new `projects`), sidebar groups "Clean up" / "App".
2. Scanning: Stop in the toolbar (Esc too), `stopping` and `stopped` stages ("Nothing was saved from this scan").
3. Results (T6, T8): "Projects" group first; project row = name, build-kind chip, risk label / path, "Last used N days ago"; recent projects unticked with a clock reason. Shared `RiskLabel.vue` (Rebuilds itself `RefreshCw`, Downloads again when needed `CloudDownload`, Check first `Eye`, existing `--kx-risk-*` tokens). `DetailsPane.vue` order: title, size, risk pill, consequence, facts, Show in Finder/Explorer/folder, Include.
4. Settings (T7): `ProjectFoldersSection.vue`, `ExclusionsSection.vue` above a closed Advanced; minus buttons, "Add Folder…" native picker, "Auto-detected" badge, "Reset to auto-detected", quiet "Saved" tick; home folder itself refused.
5. Full Disk Access sheet (T9): `onboarding/FullDiskAccessSheet.vue` on `ui/Sheet.vue`, 440px; states needs-access / waiting (re-check on focus) / granted (`ShieldCheck`, auto-close 1.2 s). Sidebar dot stays orange after "Not now".
6. Cleaned + History: centred "moved to Trash" summary, before/after bar, Undo / Empty Trash… / Done; History rows with expandable items, risk label, icon "Show in Finder".

Tokens map to the existing `--kx-*` variables and Tailwind classes; no new palette. New i18n keys proposed on the page need en and vi.
