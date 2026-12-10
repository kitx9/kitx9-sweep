import type { WindowOs } from '../../composables/useWindowLook';

/** The i18n key of "Show in Finder" / "Show in Explorer" / "Show in folder" for `os`. */
export function revealLabelKey(os: WindowOs): string {
  return `details.reveal.${os}`;
}

/** The i18n key of the icon button's accessible name (it takes `{title}`) for `os`. */
export function revealAriaKey(os: WindowOs): string {
  return `history.reveal.${os}`;
}
