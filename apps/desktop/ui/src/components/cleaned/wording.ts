// Wording of the Cleaned view.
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
