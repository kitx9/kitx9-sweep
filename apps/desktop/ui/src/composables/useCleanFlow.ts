// Shared state of the consumer flow, kept across the Smart Scan, Scanning,
// Results and Cleaned pages. One module-level instance for the app.
import { computed, reactive, readonly } from 'vue';
import { cleanSelected, type CleanResult, type ConsumerItem, type DiskSpace, type ScanProgress } from '../api/consumer';
import { formatApiError } from '../api/errors';
import type { UndoReport } from '../api/runs';
import { t } from '../i18n';

type Phase = 'idle' | 'scanning' | 'results' | 'cleaning' | 'cleaned' | 'error';

const state = reactive({
  phase: 'idle' as Phase,
  progress: null as ScanProgress | null,
  items: [] as ConsumerItem[],
  /** Ids the user has included in the clean. */
  included: new Set<string>(),
  disk: null as DiskSpace | null,
  result: null as CleanResult | null,
  /** Show the Undo banner on other pages: the last clean is still in the Trash. */
  undoBanner: false,
  /** What the last Undo put back; set from the Cleaned page or from the banner. */
  undoReport: null as UndoReport | null,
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
    /**
     * Store scan results. The first ticks are the engine's (`selected`): it
     * leaves out recent, in-use and "Check first" items. Locked items and
     * "Check first" items never start ticked, whatever it says.
     */
    setItems(items: ConsumerItem[]) {
      state.items = items;
      state.included = new Set(
        items.filter((i) => i.selected && !isLocked(i) && !isCheckFirst(i)).map((i) => i.id),
      );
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
      state.undoReport = null;
      state.undoBanner = r !== null;
    },
    setUndoReport(r: UndoReport | null) {
      state.undoReport = r;
    },
    /** The banner goes away: dismissed, or nothing is left in the Trash to undo. */
    closeUndoBanner() {
      state.undoBanner = false;
    },
    /**
     * Moves the ticked items to the Trash. Resolves to null when the Cleaned
     * screen is ready, or to a message when the clean failed; the selection is
     * kept then, so the user can try again. `confirmedCheckFirst` is the
     * backend's consent flag for items marked "Check first".
     */
    async cleanSelectedItems(confirmedCheckFirst: boolean): Promise<string | null> {
      state.phase = 'cleaning';
      let result: CleanResult;
      try {
        result = await cleanSelected(
          selectedItems.value.map((item) => item.id),
          confirmedCheckFirst,
        );
      } catch (err) {
        state.phase = 'results';
        return formatApiError(err, t('results.confirm.failed'));
      }
      state.result = result;
      state.undoReport = null;
      state.undoBanner = true;
      state.phase = 'cleaned';
      return null;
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
        undoBanner: false,
        undoReport: null,
        error: null,
      });
    },
  };
}
