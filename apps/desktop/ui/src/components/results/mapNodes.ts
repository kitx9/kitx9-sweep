// Builds the Results map (group -> item tree) from the items of a scan.
import type { ConsumerItem } from '../../api/consumer';
import type { Category } from '../../api/types.gen';
import { isCheckFirst, isLocked } from '../../composables/useCleanFlow';
import { formatPath } from '../../format';
import { t } from '../../i18n';
import { groupItems } from '../scan/groups';
import type { MapColor, TreemapNode } from '../scan/treemap';
import { itemTitle } from './format';
import { isProjectBuild, lastUsedText, projectParts } from './project';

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

function itemNode(item: ConsumerItem, included: ReadonlySet<string>, color: MapColor): TreemapNode {
  const risky = isCheckFirst(item);
  const project = isProjectBuild(item) ? projectParts(item.path) : null;
  const lastUsed = project ? lastUsedText(item) : null;
  const consequence = [item.consequence, lastUsed && `${lastUsed}.`].filter(Boolean).join(' ');
  return {
    id: item.id,
    label: project ? `${project.name} · ${project.kind}` : itemTitle(item),
    sizeBytes: item.bytes_reclaimable,
    colorToken: risky ? RISKY_COLOR : color,
    excluded: !included.has(item.id),
    consequence: consequence || undefined,
    paths: [formatPath(item.path)],
    revealPath: item.path,
    risk: item.risk,
    risky,
    needsTerminal: item.needs_terminal === true,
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
    return { id: groupNodeId(group.category), label, sizeBytes: group.bytes, colorToken: color, children };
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
