// Wording and sizes of the Results view (List, Clean bar and confirmation).
import type { ConsumerItem } from '../../api/consumer';
import type { Lang } from '../../api/types.gen';
import { currentLang } from '../../i18n';

/**
 * The name of an item for the people using the app: the title the backend
 * wrote for it, else its rule in words. The rule id is never shown.
 */
export function itemTitle(item: ConsumerItem): string {
  return item.title || humanizeRule(item.rule);
}

/**
 * A rule id in words: `xcode.derived-data` becomes `Derived data`. The group
 * (`xcode`) already names the row group, so only the rule's own name is used.
 */
export function humanizeRule(rule: string): string {
  // Without a dot the whole id is the name.
  const name = rule.slice(rule.indexOf('.') + 1);
  const words = name.split(/[-_]+/).filter(Boolean).join(' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
}

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB'];

/**
 * A size from the scan in decimal units (1 KB is 1000 bytes), with the `~` of
 * an estimate: `~883 MB`, `~1.04 GB`.
 */
export function formatSize(bytes: number, lang: Lang = currentLang.value): string {
  let value = bytes;
  let unit = 0;
  // 999.5 would round to 1,000, so it moves up to the next unit.
  while (value >= 999.5 && unit < UNITS.length - 1) {
    value /= 1000;
    unit += 1;
  }
  const digits = unit === 0 ? 0 : value < 10 ? 2 : value < 100 ? 1 : 0;
  const number = new Intl.NumberFormat(lang, { maximumFractionDigits: digits }).format(value);
  return `~${number} ${UNITS[unit]}`;
}
