// Shared state of the consumer flow, kept across the Smart Scan, Scanning,
// Results and Cleaned pages. One module-level instance for the app.
import { computed, reactive, readonly } from 'vue';
import { cleanSelected, type CleanResult, type ConsumerItem, type DiskSpace, type ScanProgress } from '../api/consumer';
import { formatApiError } from '../api/errors';
import type { UndoReport } from '../api/runs';
import { t } from '../i18n';
import { reducedMotion } from './useCountUp';

type Phase = 'idle' | 'scanning' | 'results' | 'cleaning' | 'cleaned' | 'error';

const state = reactive({
  phase: 'idle' as Phase,
  progress: null as ScanProgress | null,
  items: [] as ConsumerItem[],
  /** Ids the user has included in the clean. */
  included: new Set<string>(),
  disk: null as DiskSpace | null,
  result: null as CleanResult | null,
  /** When the last clean finished, for the Cleaned toolbar. */
  cleanedAt: null as number | null,
  /** The clean the Undo toast offers on other screens. It outlives Done. */
  undoOffer: null as Pick<CleanResult, 'run_id' | 'moved_bytes'> | null,
  /** The running clean, for the Clean bar. `done` stays null until the backend answers. */
  cleaning: null as { total: number; done: number | null } | null,
  /** Ids that left the list for the Trash; Undo brings them back. */
  departed: new Set<string>(),
  /** What the last Undo put back; set from the Cleaned page or from the toast. */
  undoReport: null as UndoReport | null,
  /** Bumps after an Undo from the toast; an open History list reads its runs again. */
  toastUndos: 0,
  error: null as string | null,
});

/** The rows leave one after another, this far apart... */
const STAGGER_MS = 60;
/** ...in at most this many steps, so a long clean does not drag. */
const MAX_STEPS = 10;
/** How long the last row takes to leave: `--kx-duration-spring`, or the fade under reduced motion. */
const LEAVE_MS = 450;
const LEAVE_REDUCED_MS = 120;

/** Goes up with every new scan or reset, so rows still leaving an old list stop. */
let listVersion = 0;

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/** Takes the moved rows off the list, counting them up in the Clean bar. */
async function leaveRows(ids: string[]): Promise<void> {
  const version = listVersion;
  const reduced = reducedMotion();
  const steps = reduced ? Math.min(ids.length, 1) : Math.min(ids.length, MAX_STEPS);
  for (let step = 1; step <= steps && version === listVersion; step++) {
    const done = Math.ceil((ids.length * step) / steps);
    state.departed = new Set(ids.slice(0, done));
    state.cleaning = { total: ids.length, done };
    await wait(step < steps ? STAGGER_MS : reduced ? LEAVE_REDUCED_MS : LEAVE_MS);
  }
}

function forgetClean(): void {
  listVersion++;
  state.cleaning = null;
  state.departed = new Set();
}

/** Whether the row has left the list for the Trash. */
export function isLeaving(id: string): boolean {
  return state.departed.has(id);
}

/** Risky items start left out and say "Check first". */
export function isCheckFirst(item: ConsumerItem): boolean {
  return item.risk === 'user_data';
}

/** The one-click clean never runs native cleanup commands, nor what the engine will not plan. */
export function isLocked(item: ConsumerItem): boolean {
  return !item.plannable || item.needs_terminal === true;
}

function storeResult(result: CleanResult | null): void {
  state.result = result;
  state.cleanedAt = result ? Date.now() : null;
  state.undoReport = null;
  state.undoOffer = result ? { run_id: result.run_id, moved_bytes: result.moved_bytes } : null;
}

/** Back to the start of the flow; the disk reading stays. */
function clearFlow(): void {
  forgetClean();
  Object.assign(state, {
    phase: 'idle',
    progress: null,
    items: [],
    included: new Set<string>(),
    result: null,
    cleanedAt: null,
    undoOffer: null,
    undoReport: null,
    error: null,
  });
}

export function useCleanFlow() {
  const selectedItems = computed(() =>
    state.items.filter((i) => state.included.has(i.id) && !state.departed.has(i.id)),
  );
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
      forgetClean();
      state.items = items;
      state.included = new Set(
        items.filter((i) => i.selected && !isLocked(i) && !isCheckFirst(i)).map((i) => i.id),
      );
    },
    setIncluded(id: string, included: boolean) {
      // The selection is on its way to the Trash: it cannot change now.
      if (state.phase === 'cleaning') return;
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
      storeResult(r);
    },
    setUndoReport(r: UndoReport | null) {
      state.undoReport = r;
      // What was put back belongs on the list again.
      if (r && r.restored_count > 0) forgetClean();
    },
    /** The Clean bar goes back to the selection once the clean is over. */
    clearCleanProgress() {
      if (state.phase !== 'cleaning') state.cleaning = null;
    },
    noteToastUndo() {
      state.toastUndos += 1;
    },
    /** The toast goes away: timed out, dismissed, or nothing is left to undo. */
    closeUndoOffer() {
      state.undoOffer = null;
    },
    /**
     * Moves the ticked items to the Trash, then takes their rows off the list.
     * Resolves to null when the Cleaned screen is ready, or to a message when
     * the clean failed; the selection is kept then, so the user can try again.
     * `confirmedCheckFirst` is the backend's consent flag for items marked
     * "Check first".
     */
    async cleanSelectedItems(confirmedCheckFirst: boolean): Promise<string | null> {
      const ids = selectedItems.value.map((item) => item.id);
      state.phase = 'cleaning';
      state.cleaning = { total: ids.length, done: null };
      let result: CleanResult;
      try {
        result = await cleanSelected(ids, confirmedCheckFirst);
      } catch (err) {
        state.phase = 'results';
        state.cleaning = null;
        return formatApiError(err, t('results.confirm.failed'));
      }
      // Rows the clean left alone stay where they are.
      const skipped = new Set(result.skipped.map((s) => s.id));
      await leaveRows(ids.filter((id) => !skipped.has(id)));
      storeResult(result);
      state.phase = 'cleaned';
      return null;
    },
    setError(e: string | null) {
      state.error = e;
      if (e) state.phase = 'error';
    },
    reset() {
      clearFlow();
    },
    /** Done with the Cleaned screen: start over, but keep offering Undo. */
    finish() {
      const offer = state.undoOffer;
      clearFlow();
      state.undoOffer = offer;
    },
  };
}
