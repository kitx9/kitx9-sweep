/**
 * The sizes an icon is drawn at, in CSS pixels. 16, 20 and 24 are the main
 * ones; 64 is for a screen's large result mark.
 */
export const ICON_SIZES = [12, 14, 16, 20, 24, 32, 64] as const;

export type IconSize = (typeof ICON_SIZES)[number];

/**
 * Stroke width in grid units per size. The set is drawn at 1.5 on the 24 grid;
 * smaller sizes get a slightly heavier stroke so lines stay about a pixel
 * or more wide and read as crisply as at 24.
 */
export const ICON_STROKE: Record<IconSize, number> = {
  12: 2,
  14: 1.9,
  16: 1.75,
  20: 1.6,
  24: 1.5,
  32: 1.35,
  64: 1.25,
};
