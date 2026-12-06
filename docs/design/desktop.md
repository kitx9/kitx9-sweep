# Desktop design system

The desktop app (`apps/desktop/ui`) should feel like a calm, precise tool that a careful developer trusts. These
rules apply to every page and component. When a page needs something this document does not cover, add it here in
the same change.

## Principles

* **Calm.** Neutral surfaces, one accent, generous whitespace. No gradients, glows, ring gauges or coloured icon
  tiles. No marketing words and no fake urgency.
* **Honest.** Never show a number the engine did not give. Sizes from a scan are estimates and keep their `~`.
  Trashed bytes are "pending in trash", never "freed". When a value is unknown, say so (for example "Disk access not
  checked") rather than guessing.
* **Colour carries meaning, never alone.** Every coloured state also has text (a badge label, a legend entry, an
  `aria-label`).

## Tokens

All tokens live in `apps/desktop/ui/src/style.css`. Each is a CSS variable (`--kx-*`) defined once for light
(`:root`) and once for dark (`:root[data-theme='dark']`), and exposed to Tailwind 4 through `@theme`. The default
Tailwind palette is switched off (`--color-*: initial`), so `bg-slate-100`, `text-white` or a hex value produce no
CSS. Pages use the token utilities only.

### Colour

| Token (utility suffix) | Use |
| --- | --- |
| `bg` | App background behind cards (`bg-bg`). |
| `surface` | Cards, sidebar, header, dialogs, inputs. |
| `surface-2` | Subtle fill: table headers, row hover, inset panels, the track of a bar. |
| `surface-3` | Stronger fill: active nav item, neutral badges. |
| `line` | Borders and dividers. |
| `line-strong` | Input and dashed empty-state borders. |
| `text` | Primary text (`text-text`). |
| `muted` | Secondary text: subtitles, labels, table headers. |
| `subtle` | Quietest text that still passes AA: hints, footnotes, group labels. |
| `accent` | Deep teal. Links, focus ring, selected state, the primary button fill. |
| `accent-fg` | Text on an `accent` fill. |
| `accent-soft` | Accent tint: selected rows and chips. |
| `accent-strong` | Text on `accent-soft`. |
| `accent-hover`, `accent-line` | Primary button hover; accent-tinted borders. |
| `pending`, `pending-soft`, `pending-line`, `pending-solid` | Amber. **Only** "pending in trash" and "waiting for approval". |
| `danger`, `danger-soft`, `danger-line` | Red text, tint and border. **Only** destructive actions (purge, cannot be undone) and errors. |
| `danger-solid`, `danger-hover`, `danger-fg` | Fill, hover and text of the danger button. |
| `ok`, `ok-soft`, `ok-line`, `ok-solid` | Green. Finished well: applied, purge complete, permission granted. |
| `risk-regenerable`, `risk-redownload`, `risk-user-data`, `risk-protected` (+ `-soft`) | Risk badges: muted green, steel blue, plum and grey. Never amber or red. |
| `fill-muted`, `fill-free` | SegmentedBar: space in use that the app does not touch; free space. |
| `chart-1` … `chart-5` | SegmentedBar series for a breakdown by category, in order. |
| `scrim` | Backdrop behind a modal dialog. |

Every text token passes WCAG AA (4.5:1) on `bg`, `surface` and `surface-2`, and every `*-soft` pair passes on its
tint, in both themes. Check new pairs before adding them.

The accent is the same value for text and for the primary fill within a theme (`#0d7068` light, `#3fbfae` dark).
Dark mode inverts the primary button: light teal fill with dark `accent-fg` text.

### Type

The font is the system UI stack (`font-sans`); `font-mono` is only for paths, hashes, run ids and the confirmation
code. Every number uses tabular figures: the body sets `font-variant-numeric: tabular-nums`, so sizes, counts and
times line up without extra classes.

| Utility | Size / line | Use |
| --- | --- | --- |
| `text-title` | 20 / 28 px | Page title (one `h1` per page, through `PageHeader`). |
| `text-figure` | 24 / 32 px | The value in a `StatTile`. |
| `text-section` | 15 / 22 px | Card titles, empty-state titles. |
| `text-body` | 14 / 20 px | Body text, buttons, nav (the default). |
| `text-caption` | 12 / 16 px | Labels, legends, badges, table meta. |

Weights: 600 for titles and figures, 500 for labels and buttons, 400 otherwise.

### Radius, shadow, spacing

* `rounded-card` (10 px) for cards, tiles, panels and dialogs; `rounded-control` (6 px) for buttons, inputs and
  segmented controls; `rounded-full` for badges, dots and bars.
* `shadow-card` is a very soft shadow for cards; `shadow-overlay` for dialogs and popovers only.
* Spacing uses the 4 px Tailwind scale plus named spaces: `p-page` (24 px around a page), `p-card` / `px-card`
  (20 px inside a card), `w-sidebar` (220 px), `h-header` (48 px). Prefer `gap-6` between page sections and
  `gap-3`/`gap-4` inside a card.

## Theme

`composables/useTheme.ts` owns the theme. The header's segmented control offers System, Light and Dark. The choice is
stored in `localStorage` under `kitx9-sweep.theme` (every access is wrapped in `try/catch`; without storage the
choice lasts for the session). System follows `prefers-color-scheme` live. The resolved theme is written to
`<html data-theme="light|dark">` and `color-scheme` before the app mounts, so there is no flash. Tailwind's `dark:`
variant follows `data-theme`, but with tokens a page should almost never need it.

## Shell

* **Sidebar** (`components/shell/AppSidebar.vue`, 220 px): the app name, then grouped navigation defined in
  `components/shell/nav.ts`: Overview (Home), Clean (Scan, Plan, Approve), History (Runs), System (Doctor). Each item
  has a lucide icon. Approve shows a small amber count of plans with status `pending`, read from `list_plans` by
  `usePendingApprovals`; when the count is zero or unknown there is no badge. The footer holds the permission dot
  (`useHealth`: ok, missing or not checked; it says "not checked" until the doctor reports) and the EN/VI switch.
* **Header** (`components/shell/AppHeader.vue`, 48 px): the sidebar group and page name on the left, the theme
  control on the right. Route `meta.titleKey` and `meta.groupKey` name them.
* **Language**: the footer switch changes the UI language at once and remembers it under `kitx9-sweep.lang`.
  Text the backend renders (reasons, errors, tray) still follows the configured language.

## Icons

`lucide-vue-next`, pinned to an exact version. Line icons only, `currentColor`, `stroke-width` 1.5 to 1.75, sized
`size-4` in nav and buttons, `size-5`/`size-6` in empty states. Always `aria-hidden="true"` next to text. No filled
or coloured icon backgrounds.

## Components

Shared components live in `components/ui/` and are the only place a page gets a button, card, badge or bar from.
Their prop types are in `components/ui/types.ts`.

| Component | Props and slots | Rules |
| --- | --- | --- |
| `PageHeader` | `title`, `subtitle?`; slot `actions` | Top of every page. At most one primary button in `actions`. |
| `Card` | `title?`, `subtitle?`, `flush?`; slots default, `actions` | Flat: 1 px `line` border, `shadow-card`, `rounded-card`. `flush` for edge-to-edge tables. |
| `StatTile` | `label`, `value`, `hint?`, `tone?` (`default`, `accent`, `pending`, `danger`); slot `action` | `value` arrives formatted, with its `~` when estimated. Tone colours the value only. |
| `SegmentedBar` | `segments` (`key`, `label`, `bytes`, `tone`, `estimate?`), `total`, `label?`, `showTotal?` | Widths are each segment's share of `total` (or of the sum, if larger). Space no segment covers stays an unlabelled track. The bar is `role="img"` with every value in its `aria-label`; the legend repeats them visually. Tones: `muted`, `accent`, `pending`, `free` (plus `danger`, `ok`, `chart-1..5`). |
| `Button` | `variant?` (`primary`, `secondary`, `danger`, `ghost`), `size?` (`sm`, `md`), `loading?`, `disabled?`, `type?`; emits `click` | One `primary` per screen. `danger` only for destructive actions. `loading` shows a spinner and blocks clicks. |
| `Badge` | `tone` (`neutral`, `accent`, `pending`, `danger`, `ok`, `risk-*`); slot default | Short status words only. `RiskBadge` and `PlanStatusChip` are built on it. |
| `EmptyState` | `title`, `body?`, `icon?`; slot `action` | Dashed border, centred. Say what will appear and how to get there. |
| `SegmentedControl` | `options`, `modelValue`, `label` | A radio group: arrow keys move the selection. Used by the theme and language controls. |

`StateBlock` (loading, error, empty) stays for page states that need a retry; its error variant uses the `danger`
tokens.

## Writing

* Every user-facing string goes through an i18n key in `src/i18n/en.json` and `vi.json` (real Vietnamese), or the
  generated shared catalog for domain labels.
* Sentence case. Plain words: "Pending in trash", "Waiting for approval", "Cannot be undone".
* Say what happens, not how good it is.
