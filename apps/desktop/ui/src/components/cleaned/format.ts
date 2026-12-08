const DECIMAL_UNITS = ['B', 'KB', 'MB', 'GB', 'TB'] as const;

/**
 * Formats a byte count using Finder-style decimal units (base 1000: KB, MB, GB, TB).
 * Values >= 100 that land on a whole number omit the trailing `.0` (e.g. `883 MB`).
 */
export function formatDecimalBytes(bytes: number): string {
  const safe = Number.isFinite(bytes) ? Math.max(0, bytes) : 0;
  if (safe < 1000) {
    return `${Math.round(safe)} B`;
  }
  let value = safe;
  let idx = 0;
  while (value >= 1000 && idx < DECIMAL_UNITS.length - 1) {
    value /= 1000;
    idx += 1;
  }
  const rounded = Math.round(value);
  const text = value >= 100 && Math.abs(value - rounded) < 0.05 ? String(rounded) : value.toFixed(1);
  return `${text} ${DECIMAL_UNITS[idx]}`;
}

/**
 * Plain-language label for a skipped item: prefers the backend's localized title
 * and falls back to humanizing the identifier so a raw rule id is never shown.
 */
export function humanizeSkippedTitle(title: string | undefined, id: string): string {
  const trimmed = title?.trim();
  if (trimmed) {
    return trimmed;
  }
  const words = id
    .trim()
    .split(/[._/-]+/)
    .filter((part) => part.length > 0);
  if (words.length === 0) {
    return id;
  }
  const joined = words.join(' ');
  return joined.charAt(0).toUpperCase() + joined.slice(1);
}
