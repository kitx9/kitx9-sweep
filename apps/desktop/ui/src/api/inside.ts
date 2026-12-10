// "Largest inside" of the Details pane. The Tauri command behind this wrapper
// lives in apps/desktop/src-tauri/src/inside.rs: it answers only for a "Check
// first" item of the latest scan, and its walk is bounded and read-only.
import { invoke } from '@tauri-apps/api/core';

/** A file or folder directly inside the item. */
export interface InsideEntry {
  /** The full path, which "Show in Finder" accepts. */
  path: string;
  name: string;
  is_dir: boolean;
  bytes: number;
}

export interface LargestInside {
  /** Largest first, a handful at most. */
  entries: InsideEntry[];
  /** `false` when the walk stopped early: the sizes are "at least". */
  complete: boolean;
}

export function largestInside(path: string): Promise<LargestInside> {
  return invoke<LargestInside>('largest_inside', { path });
}
