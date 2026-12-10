// What a running scan has covered, folded into the rows Smart Scan lists, so
// the list stays where it was and its rows tick off.
import { computed, reactive, ref, shallowRef } from 'vue';
import type { ScanProgress } from '../../api/consumer';
import type { Category, ItemView } from '../../api/types.gen';
import {
  lastScanRows,
  SCAN_PLACES,
  scanPlaceOf,
  type CategoryRow,
  type CategoryRowState,
  type ScanPlaceKey,
} from '../smartscan/categories';

/** One place the engine checks. Several of them make up a row. */
export interface Place {
  label: string;
  /** The project folder, for project build folders. */
  root: string | null;
  row: ScanPlaceKey;
  /** Bytes found there (an estimate). */
  bytes: number;
  /** `done`: a later place has been reported since. */
  state: 'queued' | 'active' | 'done';
}

export function useScanRows() {
  const places = reactive<Place[]>([]);
  /** The place reported last; the places reported before it are done. */
  const current = ref<Place | null>(null);
  /** The closing update, which names no place: the scan is putting its results together. */
  const finishing = ref<string | null>(null);
  /** The first update named every place to come, so a row without any has nothing to check. */
  const announced = ref(false);
  /** What the finished scan found; it replaces the running figures. */
  const result = shallowRef<readonly ItemView[] | null>(null);
  /** `found_bytes` of the previous update: the difference is what the reported place found. */
  let foundSoFar = 0;

  function find(label: string, root: string | null): Place | undefined {
    return places.find((place) => place.label === label && place.root === root);
  }

  function add(label: string, root: string | null, category?: Category): Place {
    const known = find(label, root);
    if (known) {
      return known;
    }
    const row = category ? scanPlaceOf(category) : root ? 'projects' : 'other';
    places.push({ label, root, row, bytes: 0, state: 'queued' });
    return places[places.length - 1];
  }

  function finishPlaces(): void {
    for (const place of places) {
      place.state = 'done';
    }
    current.value = null;
  }

  /** Adds one progress update. */
  function track(p: ScanProgress): void {
    const gained = Math.max(0, p.found_bytes - foundSoFar);
    foundSoFar = p.found_bytes;
    for (const next of p.places ?? []) {
      announced.value = true;
      add(next.label.trim(), next.root ?? null, next.category);
    }
    const label = p.current_label.trim();
    if (!label) {
      return;
    }
    const root = p.current_root ?? null;
    // The closing update has a label of its own ("Finishing…"): not a place.
    if (announced.value && !find(label, root) && p.done >= p.total) {
      finishPlaces();
      finishing.value = label;
      return;
    }
    const place = add(label, root);
    place.bytes += gained;
    // Several workers scan at once: an earlier place reported again stays done.
    if (place.state === 'done') {
      return;
    }
    const previous = current.value;
    if (previous && previous !== place) {
      previous.state = 'done';
    }
    place.state = 'active';
    current.value = place;
  }

  /** The scan finished: every row ticks, with the figures of its results. */
  function finish(items: readonly ItemView[]): void {
    finishPlaces();
    result.value = items;
  }

  function reset(): void {
    places.splice(0);
    current.value = null;
    finishing.value = null;
    announced.value = false;
    result.value = null;
    foundSoFar = 0;
  }

  function rowState(own: Place[]): CategoryRowState {
    if (own.length === 0) {
      return announced.value ? 'done' : 'waiting';
    }
    if (own.every((place) => place.state === 'done')) {
      return 'done';
    }
    // Once started a row stays "scanning" until all of it is done, so it never flickers.
    return own.some((place) => place.state !== 'queued') ? 'scanning' : 'waiting';
  }

  const rows = computed<CategoryRow[]>(() => {
    const final = new Map(lastScanRows(result.value).map((row) => [row.key, row]));
    return SCAN_PLACES.flatMap((key): CategoryRow[] => {
      const own = places.filter((place) => place.row === key);
      const found = result.value ? final.get(key) : undefined;
      // "Other" shows only when there is something in it.
      if (key === 'other' && own.length === 0 && !found) {
        return [];
      }
      if (result.value) {
        return [{ key, state: 'done', bytes: found?.bytes ?? 0, estimate: found?.estimate ?? false }];
      }
      const bytes = own.reduce((sum, place) => sum + place.bytes, 0);
      return [{ key, state: rowState(own), bytes, estimate: true }];
    });
  });

  return { rows, current, finishing, track, finish, reset };
}
