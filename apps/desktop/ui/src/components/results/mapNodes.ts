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

/** Block colours of the design's series: Xcode, Node.js, Rust, Python, Logs. */
const CATEGORY_COLOR: Partial<Record<Category, MapColor>> = {
  xcode: 'blue',
  node: 'orange',
  rust: 'pink',
  python: 'teal',
  logs: 'gray',
};
/** The other groups take these in turn, so no two neighbours share a colour by default. */
const OTHER_COLORS: MapColor[] = ['green', 'purple', 'blue', 'orange', 'pink', 'teal'];
/** Items whose loss costs the user something (Xcode archives in the design). */
const RISKY_COLOR: MapColor = 'purple';

const GROUP_PREFIX = 'group:';

export function groupNodeId(category: Category): string {
  return `${GROUP_PREFIX}${category}`;
}

/** One item as the Details pane reads it; the list uses it for the selected row. */
export function itemNode(
  item: ConsumerItem,
  included: ReadonlySet<string>,
  color: MapColor = 'blue',
): TreemapNode {
  const risky = isCheckFirst(item);
  const project = isProjectBuild(item) ? projectParts(item.path) : null;
  return {
    id: item.id,
    label: project ? `${project.name} · ${project.kind}` : itemTitle(item),
    sizeBytes: item.bytes_reclaimable,
    colorToken: risky ? RISKY_COLOR : color,
    excluded: !included.has(item.id),
    consequence: item.consequence,
    paths: [formatPath(item.path)],
    revealPath: item.path,
    risk: item.risk,
    risky,
    locked: isLocked(item),
    note: leftOutReason(item, included.has(item.id))?.text,
    project: project ? { folder: formatPath(project.folder), lastUsed: lastUsedAgo(item) } : undefined,
  };
}

/**
 * One block per tool group, largest first; a group with more than one item
 * opens into its items. A group of one item is that item, named by its group.
 */
export function buildMapNodes(items: readonly ConsumerItem[], included: ReadonlySet<string>): TreemapNode[] {
  let other = 0;
  return groupItems(items as ConsumerItem[]).map((group) => {
    const color = CATEGORY_COLOR[group.category] ?? OTHER_COLORS[other++ % OTHER_COLORS.length];
    const label = group.category === 'project_build' ? t('results.groups.projects') : t(`category.${group.category}`);
    const children = (group.items as ConsumerItem[]).map((item) => itemNode(item, included, color));
    if (children.length === 1) {
      return { ...children[0], label };
    }
    // A group that cannot be ticked says why only when its items agree.
    const notes = new Set(children.map((child) => child.note));
    const note = children.every((child) => child.locked) && notes.size === 1 ? children[0].note : undefined;
    return { id: groupNodeId(group.category), label, sizeBytes: group.bytes, colorToken: color, children, note };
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
