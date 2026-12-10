// What the Results list shows: its groups and rows, after search and sort.
import type { ConsumerItem } from '../../api/consumer';
import type { Category } from '../../api/types.gen';
import { formatPath } from '../../format';
import { t } from '../../i18n';
import { itemTitle } from './format';
import { isProjectBuild, projectParts } from './project';

export type SortKey = 'size' | 'name' | 'used';

export const SORT_KEYS: readonly SortKey[] = ['size', 'name', 'used'];

export interface ListGroup {
  category: Category;
  items: ConsumerItem[];
  /** The size of the rows listed. */
  bytes: number;
}

/** A project build folder is named by its project, with the folder as its kind. */
export function rowName(item: ConsumerItem): { name: string; kind: string | null } {
  if (!isProjectBuild(item)) return { name: itemTitle(item), kind: null };
  const { name, kind } = projectParts(item.path);
  return { name, kind };
}

export function groupTitle(category: Category): string {
  return category === 'project_build' ? t('results.groups.projects') : t(`category.${category}`);
}

/** The colour of a group's icon, in its header and in the Details pane. */
const GROUP_COLOR: Partial<Record<Category, string>> = {
  project_build: 'var(--kx-map-indigo)',
  xcode: 'var(--kx-map-blue)',
  node: 'var(--kx-map-green)',
  rust: 'var(--kx-map-orange)',
  python: 'var(--kx-map-teal)',
  browser: 'var(--kx-map-purple)',
};

export function groupColor(category: Category): string {
  return GROUP_COLOR[category] ?? 'var(--kx-map-gray)';
}

function matches(item: ConsumerItem, needle: string): boolean {
  const { name, kind } = rowName(item);
  return [name, kind ?? '', item.path, formatPath(item.path), groupTitle(item.category)].some((text) =>
    text.toLocaleLowerCase().includes(needle),
  );
}

const bySize = (a: ConsumerItem, b: ConsumerItem) => b.bytes_reclaimable - a.bytes_reclaimable;

const COMPARE: Record<SortKey, (a: ConsumerItem, b: ConsumerItem) => number> = {
  size: bySize,
  name: (a, b) => rowName(a).name.localeCompare(rowName(b).name) || bySize(a, b),
  // Longest unused first; items the scan has no date for go last.
  used: (a, b) => (a.last_used_ms ?? Infinity) - (b.last_used_ms ?? Infinity) || bySize(a, b),
};

const total = (items: readonly ConsumerItem[]) => items.reduce((sum, item) => sum + item.bytes_reclaimable, 0);

/**
 * The items grouped by tool: Projects first, then the largest group first. The
 * group order is set by everything found, so it holds still while the user
 * searches or sorts; only the rows inside a group are filtered and re-ordered.
 */
export function listGroups(items: readonly ConsumerItem[], query: string, sort: SortKey): ListGroup[] {
  const byCategory = new Map<Category, ConsumerItem[]>();
  for (const item of items) {
    const list = byCategory.get(item.category) ?? [];
    list.push(item);
    byCategory.set(item.category, list);
  }
  const needle = query.trim().toLocaleLowerCase();
  return [...byCategory]
    .map(([category, all]) => ({ category, all, size: total(all) }))
    .sort(
      (a, b) =>
        Number(b.category === 'project_build') - Number(a.category === 'project_build') ||
        b.size - a.size ||
        a.category.localeCompare(b.category),
    )
    .map(({ category, all }) => {
      const shown = (needle ? all.filter((item) => matches(item, needle)) : [...all]).sort(COMPARE[sort]);
      return { category, items: shown, bytes: total(shown) };
    })
    .filter((group) => group.items.length > 0);
}
