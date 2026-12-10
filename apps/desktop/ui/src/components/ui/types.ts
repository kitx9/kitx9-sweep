/** Shared prop types of the base components in this folder. */

export type ButtonVariant = 'primary' | 'secondary' | 'danger' | 'ghost';
export type ButtonSize = 'sm' | 'md';

export type BadgeTone =
  | 'neutral'
  | 'accent'
  | 'pending'
  | 'danger'
  | 'ok'
  | 'risk-regenerable'
  | 'risk-redownload'
  | 'risk-user-data'
  | 'risk-protected';

export type SegmentTone =
  /** Space in use that this app does not touch. */
  | 'muted'
  /** Reclaimable, or the thing the bar is about. */
  | 'accent'
  /** Pending in trash. */
  | 'pending'
  /** Free space. */
  | 'free'
  | 'danger'
  | 'ok'
  /** Neutral series for a breakdown by category, in order. */
  | 'chart-1'
  | 'chart-2'
  | 'chart-3'
  | 'chart-4'
  | 'chart-5';

export interface Segment {
  key: string;
  /** Already translated. */
  label: string;
  /** Size in bytes, exactly as the engine reported it. */
  bytes: number;
  /** Colour; defaults to the chart series in order. */
  tone?: SegmentTone;
  /** The engine marked this size as an estimate: shown with `~`. */
  estimate?: boolean;
}

export interface SegmentedOption<T extends string = string> {
  value: T;
  /** Visible text; already translated. */
  label: string;
  /** Read out instead of `label` when the visible text is a short code. */
  ariaLabel?: string;
  /** An icon of the app's set. */
  icon?: import('../icons').IconName;
}

export type StatTone = 'default' | 'accent' | 'pending' | 'danger';
