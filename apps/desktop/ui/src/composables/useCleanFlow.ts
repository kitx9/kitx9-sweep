// Shared state of the consumer flow, kept across the Smart Scan, Scanning,
// Results and Cleaned pages. One module-level instance for the app.
import { computed, reactive, readonly } from 'vue';
import type { CleanResult, ConsumerItem, DiskSpace, ScanProgress } from '../api/consumer';

type Phase = 'idle' | 'scanning' | 'results' | 'cleaning' | 'cleaned' | 'error';

const state = reactive({
  phase: 'idle' as Phase,
  progress: null as ScanProgress | null,
  items: [] as ConsumerItem[],
  /** Ids the user has included in the clean. */
  included: new Set<string>(),
  disk: null as DiskSpace | null,
  result: null as CleanResult | null,
  error: null as string | null,
});

/** Risky items start left out and say "Check first". */
export function isCheckFirst(item: ConsumerItem): boolean {
  return item.risk === 'user_data';
}

/** The one-click clean never runs native cleanup commands, nor what the engine will not plan. */
export function isLocked(item: ConsumerItem): boolean {
  return !item.plannable || item.needs_terminal === true;
}

export function useCleanFlow() {
  const selectedItems = computed(() => state.items.filter((i) => state.included.has(i.id)));
  const selectedBytes = computed(() =>
    selectedItems.value.reduce((sum, i) => sum + i.bytes_reclaimable, 0),
  );
  const needsCheckFirstConfirm = computed(() => selectedItems.value.some(isCheckFirst));

  return {
    state: readonly(state),
    selectedItems,
    selectedBytes,
    needsCheckFirstConfirm,
    setPhase(phase: Phase) {
      state.phase = phase;
    },
    setProgress(p: ScanProgress | null) {
      state.progress = p;
    },
    /** Store scan results; unlocked, non-risky items start included. */
    setItems(items: ConsumerItem[]) {
      state.items = items;
      state.included = new Set(items.filter((i) => !isLocked(i) && !isCheckFirst(i)).map((i) => i.id));
    },
    setIncluded(id: string, included: boolean) {
      // A locked item never joins the clean, whichever view asks.
      if (included && state.items.some((i) => i.id === id && isLocked(i as ConsumerItem))) return;
      const next = new Set(state.included);
      if (included) next.add(id);
      else next.delete(id);
      state.included = next;
    },
    setDisk(d: DiskSpace | null) {
      state.disk = d;
    },
    setResult(r: CleanResult | null) {
      state.result = r;
    },
    setError(e: string | null) {
      state.error = e;
      if (e) state.phase = 'error';
    },
    reset() {
      Object.assign(state, {
        phase: 'idle',
        progress: null,
        items: [],
        included: new Set<string>(),
        result: null,
        error: null,
      });
    },
  };
}
