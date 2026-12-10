// Builds the Results map (group -> item tree) from the items of a scan.
import type { ConsumerItem } from '../../api/consumer';
import type { Category } from '../../api/types.gen';
import { isCheckFirst, isLocked } from '../../composables/useCleanFlow';
import { formatPath } from '../../format';
import { t } from '../../i18n';
import { groupItems } from '../scan/groups';
import type { MapColor, TreemapNode } from '../scan/treemap';
import { itemTitle } from './format';
import { leftOutReason } from './leftOut';
import { isProjectBuild, lastUsedAgo, projectParts } from './project';

/** The colour of each group in the design; the groups it does not name are grey. */
const CATEGORY_COLOR: Partial<Record<Category, MapColor>> = {
  project_build: 'indigo',
  xcode: 'blue',
  node: 'green',
  rust: 'orange',
  python: 'teal',
  browser: 'purple',
};

const GROUP_PREFIX = 'group:';

export function groupNodeId(category: Category): string {
  return `${GROUP_PREFIX}${category}`;
}

/** One item as the Details pane reads it; the list uses it for the selected row. */
export function itemNode(item: ConsumerItem, included: ReadonlySet<string>): TreemapNode {
  const risky = isCheckFirst(item);
  const project = isProjectBuild(item) ? projectParts(item.path) : null;
  const leftOut = leftOutReason(item, included.has(item.id));
  return {
    id: item.id,
    label: project ? `${project.name} · ${project.kind}` : itemTitle(item),
    title: project ? project.name : itemTitle(item),
    kind: project?.kind,
    category: item.category,
    rule: item.rule,
    lastUsed: lastUsedAgo(item) ?? undefined,
    project: project ? formatPath(project.folder) : undefined,
    recent: leftOut?.kind === 'recent',
    sizeBytes: item.bytes_reclaimable,
    excluded: !included.has(item.id),
    consequence: item.consequence,
    paths: [formatPath(item.path)],
    revealPath: item.path,
    risk: item.risk,
    risky,
    locked: isLocked(item),
    note: leftOut?.text,
  };
}

/** One frame per tool group, largest first, with one tile per item inside it. */
export function buildMapNodes(items: readonly ConsumerItem[], included: ReadonlySet<string>): TreemapNode[] {
  return groupItems(items as ConsumerItem[]).map((group) => {
    const label = group.category === 'project_build' ? t('results.groups.projects') : t(`category.${group.category}`);
    const children = (group.items as ConsumerItem[]).map((item) => itemNode(item, included));
    // A group that cannot be ticked says why only when its items agree.
    const notes = new Set(children.map((child) => child.note));
    const note = children.every((child) => child.locked) && notes.size === 1 ? children[0].note : undefined;
    return {
      id: groupNodeId(group.category),
      label,
      category: group.category,
      sizeBytes: group.bytes,
      colorToken: CATEGORY_COLOR[group.category] ?? 'gray',
      children,
      note,
    };
  });
}

/**
 * The item ids a map node stands for: the item itself, or every item of a
 * group. Locked items (not plannable, or needing a terminal) are left out.
 */
export function itemIdsFor(id: string, items: readonly ConsumerItem[]): string[] {
  const matches = id.startsWith(GROUP_PREFIX)
    ? items.filter((item) => groupNodeId(item.category) === id)
    : items.filter((item) => item.id === id);
  return matches.filter((item) => !isLocked(item)).map((item) => item.id);
}
