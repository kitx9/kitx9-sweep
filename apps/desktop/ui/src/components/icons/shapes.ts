/**
 * Small geometry helpers for drawing icons on the 24 × 24 grid. Each returns
 * SVG path data, so every icon stays a list of plain paths.
 */

export type Point = readonly [number, number];

/** Rounds to two decimals so the path data stays short. */
function n(value: number): string {
  return String(Math.round(value * 100) / 100);
}

/** A full circle. */
export function circle(cx: number, cy: number, r: number): string {
  return `M${n(cx - r)} ${n(cy)}a${n(r)} ${n(r)} 0 1 0 ${n(2 * r)} 0a${n(r)} ${n(r)} 0 1 0 ${n(-2 * r)} 0z`;
}

/** A rectangle with corner radius `r`. */
export function rect(x: number, y: number, w: number, h: number, r = 0): string {
  if (r <= 0) return `M${n(x)} ${n(y)}h${n(w)}v${n(h)}h${n(-w)}z`;
  const a = `a${n(r)} ${n(r)} 0 0 1`;
  return (
    `M${n(x + r)} ${n(y)}h${n(w - 2 * r)}${a} ${n(r)} ${n(r)}v${n(h - 2 * r)}${a} ${n(-r)} ${n(r)}` +
    `h${n(-(w - 2 * r))}${a} ${n(-r)} ${n(-r)}v${n(-(h - 2 * r))}${a} ${n(r)} ${n(-r)}z`
  );
}

/** A dot: a zero-length line that the round cap turns into a disc. */
export function dot(x: number, y: number): string {
  return `M${n(x)} ${n(y)}h.01`;
}

/** Straight segments through `points`, closed unless `closed` is false. */
export function poly(points: readonly Point[], closed = true): string {
  const d = points.map(([x, y], i) => `${i === 0 ? 'M' : 'L'}${n(x)} ${n(y)}`).join('');
  return closed ? `${d}z` : d;
}

/** Turns `points` clockwise by `deg` around (cx, cy), then moves them by (dx, dy). */
export function turn(points: readonly Point[], deg: number, dx = 0, dy = 0, cx = 12, cy = 12): Point[] {
  const a = (deg * Math.PI) / 180;
  const cos = Math.cos(a);
  const sin = Math.sin(a);
  return points.map(([x, y]) => {
    const rx = x - cx;
    const ry = y - cy;
    return [cx + rx * cos - ry * sin + dx, cy + rx * sin + ry * cos + dy] as const;
  });
}

/**
 * A toothed wheel: `teeth` flat-topped teeth between radius `inner` and
 * `outer`. `top` and `base` are the half-angles (degrees) of a tooth at its
 * top and at its base.
 */
export function wheel(cx: number, cy: number, outer: number, inner: number, teeth: number, top: number, base: number): string {
  const at = (deg: number, r: number): string => {
    const a = (deg * Math.PI) / 180;
    return `${n(cx + r * Math.cos(a))} ${n(cy + r * Math.sin(a))}`;
  };
  const step = 360 / teeth;
  let d = '';
  for (let i = 0; i < teeth; i++) {
    const mid = step * i - 90;
    d += i === 0 ? `M${at(mid - base, inner)}` : '';
    d += `L${at(mid - top, outer)}A${n(outer)} ${n(outer)} 0 0 1 ${at(mid + top, outer)}`;
    d += `L${at(mid + base, inner)}A${n(inner)} ${n(inner)} 0 0 1 ${at(mid + step - base, inner)}`;
  }
  return `${d}z`;
}
