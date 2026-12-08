// Item wording of the Results view (List, Clean bar and confirmation).
import type { ConsumerItem } from '../../api/consumer';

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
