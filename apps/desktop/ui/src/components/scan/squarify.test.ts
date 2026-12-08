import { describe, expect, it } from 'vitest';
import { squarify, type Rect } from './squarify';

const MB = 1_000_000;
const RECT: Rect = { x: 10, y: 20, width: 720, height: 392 };
type Block = Rect & { node: { id: string } };
/** The sample scan of the design prototype: Xcode, Node.js, Rust, Python, logs. */
const SAMPLE = [
  { id: 'xcode', size: 597 * MB },
  { id: 'node', size: 189 * MB },
  { id: 'rust', size: 189 * MB },
  { id: 'python', size: 63 * MB },
  { id: 'logs', size: 2 * MB },
];
const EDGE = 1e-6;

function area(rect: Rect): number {
  return rect.width * rect.height;
}

function overlap(a: Rect, b: Rect): number {
  const across = Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x);
  const down = Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y);
  return Math.max(0, across) * Math.max(0, down);
}

/** Inside the rect, no two overlapping, and adding up to its area: the blocks tile it. */
function expectTiles(rects: Rect[], rect: Rect = RECT): void {
  const total = rects.reduce((sum, rect2) => sum + area(rect2), 0);
  expect(Math.abs(total - area(rect)) / area(rect)).toBeLessThan(1e-9);
  for (const [i, a] of rects.entries()) {
    expect(a.width).toBeGreaterThan(0);
    expect(a.height).toBeGreaterThan(0);
    expect(a.x).toBeGreaterThanOrEqual(rect.x - EDGE);
    expect(a.y).toBeGreaterThanOrEqual(rect.y - EDGE);
    expect(a.x + a.width).toBeLessThanOrEqual(rect.x + rect.width + EDGE);
    expect(a.y + a.height).toBeLessThanOrEqual(rect.y + rect.height + EDGE);
    for (const b of rects.slice(i + 1)) {
      expect(overlap(a, b)).toBeLessThan(EDGE);
    }
  }
}

function share(rects: Block[], id: string): number {
  const rect = rects.find((r) => r.node.id === id);
  if (!rect) {
    throw new Error(`no block for ${id}`);
  }
  return area(rect) / area(RECT);
}

describe('squarify', () => {
  it('returns nothing for no nodes or an empty rect', () => {
    expect(squarify([], RECT)).toEqual([]);
    expect(squarify(SAMPLE, { ...RECT, width: 0 })).toEqual([]);
    expect(squarify(SAMPLE, { ...RECT, height: -1 })).toEqual([]);
  });

  it('gives every node one block and tiles the rect, from 1 to many nodes', () => {
    for (let count = 1; count <= 12; count += 1) {
      const nodes = Array.from({ length: count }, (_, i) => ({ id: `n${i}`, size: (i + 1) * 37 }));
      const rects = squarify(nodes, RECT);
      expect(rects.map((r) => r.node.id)).toEqual(nodes.map((n) => n.id));
      expectTiles(rects);
    }
  });

  it('tiles the rect whatever order the nodes come in', () => {
    const shuffled = [...SAMPLE].reverse();
    expectTiles(squarify(shuffled, RECT));
    expectTiles(squarify([SAMPLE[3], SAMPLE[0], SAMPLE[4], SAMPLE[2], SAMPLE[1]], RECT));
  });

  it('tiles a rect anywhere and of any shape', () => {
    for (const rect of [
      { x: 0, y: 0, width: 400, height: 400 },
      { x: -50, y: 800, width: 1200, height: 60 },
      { x: 0.5, y: 0.25, width: 300, height: 900 },
    ]) {
      expectTiles(squarify(SAMPLE, rect), rect);
    }
  });

  it('keeps block areas proportional to the sizes', () => {
    // Without the tiny node, whose block is given a minimum share.
    const sized = SAMPLE.slice(0, 4);
    const rects = squarify(sized, RECT);
    const total = sized.reduce((sum, node) => sum + node.size, 0);
    for (const node of sized) {
      expect(Math.abs(share(rects, node.id) - node.size / total)).toBeLessThan(1e-9);
    }
  });

  it('lays the nodes out in the order given, so the first one starts in the corner', () => {
    const rects = squarify([...SAMPLE].reverse(), RECT);
    expect(rects[0].node.id).toBe('logs');
    expect(rects[0].x).toBe(RECT.x);
    expect(rects[0].y).toBe(RECT.y);
  });

  it('gives tiny nodes a minimum block of about 2% of the area', () => {
    const rects = squarify(
      [
        { id: 'big', size: 1000 },
        { id: 'tiny', size: 1 },
        { id: 'none', size: 0 },
      ],
      RECT,
    );
    expect(share(rects, 'tiny')).toBeGreaterThan(0.019);
    expect(share(rects, 'tiny')).toBeLessThan(0.021);
    expect(share(rects, 'none')).toBeCloseTo(share(rects, 'tiny'), 9);
    expect(share(rects, 'big')).toBeGreaterThan(0.95);
  });

  it('shares the rect equally between nodes of size zero', () => {
    const rects = squarify(
      [
        { id: 'a', size: 0 },
        { id: 'b', size: 0 },
        { id: 'c', size: 0 },
      ],
      RECT,
    );
    for (const id of ['a', 'b', 'c']) {
      expect(share(rects, id)).toBeCloseTo(1 / 3, 9);
    }
  });

  it('keeps the blocks of a normal scan close to square', () => {
    for (const { width, height } of squarify(SAMPLE, RECT)) {
      expect(Math.max(width, height) / Math.min(width, height)).toBeLessThan(3);
    }
  });
});
