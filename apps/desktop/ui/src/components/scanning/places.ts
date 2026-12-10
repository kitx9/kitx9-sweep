// The places a scan checks, built up from its progress updates.
import { reactive, ref } from 'vue';
import type { ScanProgress } from '../../api/consumer';

export interface Place {
  key: string;
  label: string;
  /** The project folder, for project build folders. */
  root: string | null;
  /** Bytes found there (an estimate). */
  bytes: number;
  /** `done`: a later place has been reported since, so the row shows a tick. */
  state: 'queued' | 'active' | 'done';
}

export function usePlaces() {
  const places = reactive<Place[]>([]);
  /** The place reported last; the places reported before it are ticked. */
  const current = ref<Place | null>(null);
  /** The last update, which names no place: the scan is putting its results together. */
  const finishing = ref<string | null>(null);
  /** `found_bytes` of the previous event: the difference is what the reported place found. */
  let foundSoFar = 0;
  /** The first update named every place to come. */
  let announced = false;

  /** The row of a place, added as queued when the list does not have it yet. */
  function row(label: string, root: string | null): Place {
    const key = `${root ?? ''}\n${label}`;
    let place = places.find((candidate) => candidate.key === key);
    if (!place) {
      places.push({ key, label, root, bytes: 0, state: 'queued' });
      place = places[places.length - 1];
    }
    return place;
  }

  /** Ticks every place that was started or is still waiting. */
  function finishAll(): void {
    for (const place of places) {
      place.state = 'done';
    }
    current.value = null;
  }

  /** Adds one progress event to the list. */
  function track(p: ScanProgress): void {
    const gained = Math.max(0, p.found_bytes - foundSoFar);
    foundSoFar = p.found_bytes;
    for (const next of p.places ?? []) {
      announced = true;
      row(next.label.trim(), next.root ?? null);
    }
    const label = p.current_label.trim();
    if (!label) {
      return;
    }
    const root = p.current_root ?? null;
    // The closing update has a label of its own ("Finishing…"): not a place.
    const known = places.some((place) => place.label === label && place.root === root);
    if (announced && !known && p.done >= p.total) {
      finishAll();
      finishing.value = label;
      return;
    }
    const place = row(label, root);
    place.bytes += gained;
    // Reported again after a later place: it keeps its tick, so rows never flicker.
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

  function reset(): void {
    foundSoFar = 0;
    announced = false;
    finishing.value = null;
    current.value = null;
    places.splice(0);
  }

  return { places, current, finishing, track, finishAll, reset };
}
