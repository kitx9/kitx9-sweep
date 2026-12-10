// The places Smart Scan looks at, as the home screen and the Scanning screen
// list them, and how the engine's categories fold into them.
import type { ItemView, Category } from '../../api/types.gen';

/** Row order. `other` only shows when a scan found something in it. */
export const SCAN_PLACES = ['caches', 'builds', 'projects', 'logs', 'other'] as const;

export type ScanPlaceKey = (typeof SCAN_PLACES)[number];

/**
 * `idle`: before a scan, with what the last one found. `waiting`, `scanning`
 * and `done` follow a running scan.
 */
export type CategoryRowState = 'idle' | 'waiting' | 'scanning' | 'done';

export interface CategoryRow {
  key: ScanPlaceKey;
  state: CategoryRowState;
  /** `null` when nothing is known yet (no scan has finished). */
  bytes: number | null;
  /** The size keeps its `~`. */
  estimate?: boolean;
}

const PLACE_OF: Record<Category, ScanPlaceKey> = {
  node: 'caches',
  rust: 'caches',
  go: 'caches',
  python: 'caches',
  java: 'caches',
  package_manager: 'caches',
  browser: 'caches',
  app_cache: 'caches',
  system_cache: 'caches',
  xcode: 'builds',
  simulators: 'builds',
  containers: 'builds',
  temp: 'builds',
  project_build: 'projects',
  logs: 'logs',
  downloads: 'other',
  ai_assistant: 'other',
  large_old: 'other',
  other: 'other',
};

export function scanPlaceOf(category: Category): ScanPlaceKey {
  return PLACE_OF[category] ?? 'other';
}

/**
 * The home screen's rows, with what the last scan found in each. `items` is
 * `null` before the first scan.
 */
export function lastScanRows(items: readonly ItemView[] | null): CategoryRow[] {
  const found = new Map<ScanPlaceKey, { bytes: number; estimate: boolean }>();
  for (const item of items ?? []) {
    const key = scanPlaceOf(item.category);
    const sum = found.get(key) ?? { bytes: 0, estimate: false };
    found.set(key, {
      bytes: sum.bytes + item.bytes_reclaimable,
      estimate: sum.estimate || item.estimate,
    });
  }
  return SCAN_PLACES.filter((key) => key !== 'other' || (found.get(key)?.bytes ?? 0) > 0).map((key) => ({
    key,
    state: 'idle',
    bytes: items ? (found.get(key)?.bytes ?? 0) : null,
    estimate: found.get(key)?.estimate ?? false,
  }));
}
