/**
 * Squarified treemap layout, ported from the Results prototype
 * (docs/design/consumer-ui/prototype/results.html).
 *
 * Pure: no DOM and no measuring. Sizes may be in any unit (only their ratios
 * matter) and the rect may be nominal, since the map places its blocks in
 * percent of it.
 */

export interface SquarifyNode {
  id: string;
  /** What the node stands for, compared with the other nodes. */
  size: number;
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface SquarifyRect<N> extends Rect {
  node: N;
}

/**
 * A node below this share of the total is drawn as if it had it, so its block
 * stays clickable. Its label keeps the real size.
 */
const MIN_SHARE = 0.02;

/**
 * Tiles `rect` with one block per node. The blocks fill the rect exactly and
 * never overlap, whatever the order of `nodes`; largest first gives the
 * squarest blocks. Zero-sized nodes share the rect equally.
 */
export function squarify<N extends SquarifyNode>(
  nodes: readonly N[],
  rect: Rect,
): SquarifyRect<N>[] {
  const out: SquarifyRect<N>[] = [];
  if (nodes.length === 0 || !(rect.width > 0) || !(rect.height > 0)) {
    return out;
  }

  const total = nodes.reduce((sum, node) => sum + Math.max(0, node.size), 0);
  const floor = total * MIN_SHARE;
  const entries = nodes.map((node) => ({
    node,
    area: total > 0 ? Math.max(node.size, floor) : 1,
  }));
  const scale =
    (rect.width * rect.height) / entries.reduce((sum, entry) => sum + entry.area, 0);
  for (const entry of entries) {
    entry.area *= scale;
  }

  // The part of the rect that is still free.
  let x = rect.x;
  let y = rect.y;
  let width = rect.width;
  let height = rect.height;

  let start = 0;
  while (start < entries.length) {
    // Grow the strip along the short side while that makes its blocks squarer.
    const side = Math.min(width, height) ** 2;
    let end = start + 1;
    let sum = entries[start].area;
    let largest = sum;
    let smallest = sum;
    for (; end < entries.length; end += 1) {
      const next = entries[end].area;
      const nextSum = sum + next;
      const nextLargest = Math.max(largest, next);
      const nextSmallest = Math.min(smallest, next);
      if (
        worstRatio(side, nextSum, nextLargest, nextSmallest) >
        worstRatio(side, sum, largest, smallest)
      ) {
        break;
      }
      sum = nextSum;
      largest = nextLargest;
      smallest = nextSmallest;
    }

    // The last strip takes exactly what is left, so the blocks meet the edges.
    if (width >= height) {
      // A strip on the left: `strip` wide and the full height.
      const strip = end === entries.length ? width : sum / height;
      let top = y;
      for (let i = start; i < end; i += 1) {
        const bottom = i === end - 1 ? y + height : top + entries[i].area / strip;
        out.push({ node: entries[i].node, x, y: top, width: strip, height: bottom - top });
        top = bottom;
      }
      x += strip;
      width -= strip;
    } else {
      // A strip at the top: `strip` high and the full width.
      const strip = end === entries.length ? height : sum / width;
      let left = x;
      for (let i = start; i < end; i += 1) {
        const right = i === end - 1 ? x + width : left + entries[i].area / strip;
        out.push({ node: entries[i].node, x: left, y, width: right - left, height: strip });
        left = right;
      }
      y += strip;
      height -= strip;
    }
    start = end;
  }
  return out;
}

/**
 * The worst aspect ratio of a strip: `side` is the squared length of the
 * short side it lies along, `sum` the strip's area, and `largest` and
 * `smallest` the areas of its biggest and smallest block.
 */
function worstRatio(side: number, sum: number, largest: number, smallest: number): number {
  return Math.max((side * largest) / (sum * sum), (sum * sum) / (side * smallest));
}
