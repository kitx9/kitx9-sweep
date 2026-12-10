/**
 * Where every group frame and item tile of the Results map sits, in pixels.
 *
 * Pure, like `squarify`. Every group and item is placed at both levels, so the
 * map keeps one element for each and a zoom only moves them: the open group
 * takes the whole map, and the others are pushed out past its edges, the way a
 * camera closing in on that group would see them.
 */
import { squarify, type Rect } from './squarify';
import type { TreemapNode } from './treemap';

/** Space around a frame, so two frames never touch. */
const FRAME_GAP = 2;
/** Space between a frame's edge and its tiles. */
const FRAME_PAD = 3;
/** The strip a frame keeps for its name. */
const HEADER = 18;
/** Space around a tile. */
const TILE_GAP = 1.5;
/** A frame names itself only when it is larger than this. */
const NAMED_FRAME = { width: 70, height: 60 };

export interface FrameLayout {
  node: TreemapNode;
  rect: Rect;
  /** Outside the open group: faded away. */
  hidden: boolean;
  /** Big enough to carry its name. */
  named: boolean;
  tiles: { node: TreemapNode; rect: Rect }[];
}

function inset(rect: Rect, by: number): Rect {
  return {
    x: rect.x + by,
    y: rect.y + by,
    width: Math.max(0, rect.width - by * 2),
    height: Math.max(0, rect.height - by * 2),
  };
}

/** The part of a frame its tiles fill. Never empty, so every tile has a place. */
function inside(frame: Rect, header: number): Rect {
  return {
    x: frame.x + FRAME_PAD,
    y: frame.y + header,
    width: Math.max(1, frame.width - FRAME_PAD * 2),
    height: Math.max(1, frame.height - header - FRAME_PAD),
  };
}

function largestFirst(nodes: readonly TreemapNode[]) {
  return nodes
    .map((node) => ({ id: node.id, size: Math.max(0, node.sizeBytes), node }))
    .sort((a, b) => b.size - a.size);
}

/** The items of a group; a node without children stands for itself. */
export function itemsOf(group: TreemapNode): TreemapNode[] {
  return group.children?.length ? group.children : [group];
}

/**
 * One frame per group, each with its item tiles, in the order of `groups`.
 * `openId` names the group that fills the map; any other value shows them all.
 */
export function layoutMap(
  groups: readonly TreemapNode[],
  openId: string | null,
  size: { width: number; height: number },
): FrameLayout[] {
  const canvas: Rect = { x: 0, y: 0, ...size };
  const top = new Map(
    squarify(largestFirst(groups), canvas).map((rect) => {
      const frame = inset(rect, FRAME_GAP);
      const named = rect.width > NAMED_FRAME.width && rect.height > NAMED_FRAME.height;
      return [rect.node.id, { frame, named }];
    }),
  );
  const open = openId === null ? undefined : top.get(openId);

  return groups.flatMap((group): FrameLayout[] => {
    const place = top.get(group.id);
    if (!place) return [];
    const { frame, named } = place;
    const isOpen = open !== undefined && group.id === openId;
    const area = isOpen ? canvas : frame;
    const tiles = squarify(
      largestFirst(itemsOf(group)),
      inside(area, isOpen || !named ? FRAME_PAD : HEADER),
    ).map((rect) => ({ node: rect.node.node, rect: inset(rect, TILE_GAP) }));

    if (!open || isOpen) {
      return [{ node: group, rect: area, hidden: false, named: !isOpen && named, tiles }];
    }
    // The camera that turns the open group's frame into the whole map.
    const scaleX = canvas.width / Math.max(1, open.frame.width);
    const scaleY = canvas.height / Math.max(1, open.frame.height);
    const pushed = (rect: Rect): Rect => ({
      x: (rect.x - open.frame.x) * scaleX,
      y: (rect.y - open.frame.y) * scaleY,
      width: rect.width * scaleX,
      height: rect.height * scaleY,
    });
    return [
      {
        node: group,
        rect: pushed(frame),
        hidden: true,
        named: false,
        tiles: tiles.map((tile) => ({ node: tile.node, rect: pushed(tile.rect) })),
      },
    ];
  });
}
