import type { Category, Risk } from '../../api/types.gen';

/**
 * A block of the Results map and what the Details pane says about it. Labels,
 * consequences and paths arrive already translated.
 *
 * A node with children is a group: a frame on the map, its children the tiles
 * inside it. When a group leaves `excluded`, `paths`,
 * `itemCount` or `risky` out, they are taken from its children.
 */
export interface TreemapNode {
  id: string;
  /** In plain words: "Xcode build files", not a rule id. */
  label: string;
  /** Size in bytes, exactly as the engine reported it. */
  sizeBytes: number;
  /** A `--kx-map-*` colour; grey without one. */
  colorToken?: MapColor;
  /** Left out of the clean: the tile is striped. A group is left out when all its children are. */
  excluded?: boolean;
  /** The items of a group. */
  children?: TreemapNode[];
  /** One sentence on what removing it costs. */
  consequence?: string;
  /** The paths the node covers. A group lists those of its children. */
  paths?: string[];
  /** The full path of a single item, for "Show in Finder"; a group has none. */
  revealPath?: string;
  /** How risky it is to remove, for the one-line label; a group has none. */
  risk?: Risk;
  /** How many items are inside. A group counts its children; anything else is one item. */
  itemCount?: number;
  /** Losing it costs the user something: it starts left out and says "Check first". */
  risky?: boolean;
  /** Cannot join the clean. A group is locked when all its children are. */
  locked?: boolean;
  /** Why it is not in the clean, when the scan is what left it out. */
  note?: string;
  /** The heading in the Details pane, when the block's label says more than the name. */
  title?: string;
  /** For a project build folder, the folder's own name: `target`. */
  kind?: string;
  /** The rule group, for the pane's icon and subtitle. */
  category?: Category;
  /** The id of the rule that found it. */
  rule?: string;
  /** "41 days ago", when the scan recorded it. */
  lastUsed?: string;
  /** For a project build folder: the project it belongs to. */
  project?: string;
  /** It is left alone because it was used lately. */
  recent?: boolean;
}

/** The `--kx-map-*` colours: the macOS system colours of the design tokens. */
export type MapColor = 'blue' | 'indigo' | 'green' | 'orange' | 'purple' | 'teal' | 'gray';

/** How much of a node is in the clean. */
export type ExcludedState = 'included' | 'partly' | 'excluded';

export interface NodeState {
  /** "Look inside" has something to show: the node has more than one child. */
  canOpen: boolean;
  excluded: ExcludedState;
  risky: boolean;
  /** The node cannot be included; it counts as left out. */
  locked: boolean;
  paths: string[];
  itemCount: number;
}

/** What the map and the Details pane show for a node. */
export function describeNode(node: TreemapNode): NodeState {
  const children = node.children ?? [];
  if (children.length === 0) {
    return {
      canOpen: false,
      excluded: node.excluded || node.locked ? 'excluded' : 'included',
      risky: node.risky === true,
      locked: node.locked === true,
      paths: node.paths ?? [],
      itemCount: node.itemCount ?? 1,
    };
  }
  const kids = children.map(describeNode);
  const locked = node.locked ?? kids.every((kid) => kid.locked);
  // Locked children do not make a group "partly": it cannot do better without them.
  const open = locked ? [] : kids.filter((kid) => !kid.locked);
  let excluded: ExcludedState;
  if (locked || node.excluded === true) {
    excluded = 'excluded';
  } else if (node.excluded === false) {
    excluded = 'included';
  } else if (open.every((kid) => kid.excluded === 'excluded')) {
    excluded = 'excluded';
  } else if (open.some((kid) => kid.excluded !== 'included')) {
    excluded = 'partly';
  } else {
    excluded = 'included';
  }
  return {
    canOpen: children.length > 1,
    excluded,
    risky: node.risky ?? kids.some((kid) => kid.risky),
    locked,
    paths: node.paths ?? kids.flatMap((kid) => kid.paths),
    itemCount: node.itemCount ?? children.length,
  };
}
