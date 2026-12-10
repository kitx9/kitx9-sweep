<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { useRouter } from 'vue-router';
import { lastScan, scanCancel, scanStream, type ConsumerItem, type ScanProgress } from '../../api/consumer';
import { formatApiError } from '../../api/errors';
import { getOverview } from '../../api/system';
import type { ScanView } from '../../api/types.gen';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { useCountUp } from '../../composables/useCountUp';
import { useToolbarText } from '../../composables/useToolbar';
import { formatEstimate, formatPath } from '../../format';
import { t } from '../../i18n';
import { Icon } from '../icons';
import ToolbarActions from '../shell/ToolbarActions.vue';
import CategoryList from '../smartscan/CategoryList.vue';
import DiskSpaceCard from '../smartscan/DiskSpaceCard.vue';
import ScanColumn from '../smartscan/ScanColumn.vue';
import ScanOrb from '../smartscan/ScanOrb.vue';
import StateBlock from '../StateBlock.vue';
import Button from '../ui/Button.vue';
import EmptyState from '../ui/EmptyState.vue';
import { useScanRows } from './scanRows';

/** `stopping`: Stop was pressed and the engine is winding down; `stopped`: it
 * did, and nothing from this scan was saved. `done`: finished, the results
 * open in a moment. */
type Stage = 'scanning' | 'stopping' | 'stopped' | 'done' | 'empty' | 'error';

/** How long the finished ring stays before the results open. */
const DONE_HOLD_MS = 700;

const router = useRouter();
const flow = useCleanFlow();
const scanned = useScanRows();

const stage = ref<Stage>('scanning');
/** The last update. Kept here too: a stopped scan resets the flow, but the ring
 * and the list keep showing how far it got. */
const progress = ref<ScanProgress | null>(null);
const errorMessage = ref('');
/** The scan that may still write; `null` once it settled or the view went away. */
let run: object | null = null;
let openResults: ReturnType<typeof setTimeout> | undefined;
/** The saved scan a stopped scan left in place; `null` when there is none. */
const lastResults = ref<ScanView | null>(null);
/** What the finished scan found. */
const total = ref(0);

const percent = computed(() => {
  if (stage.value === 'done') {
    return 100;
  }
  const p = progress.value;
  if (!p || p.total <= 0) {
    return 0;
  }
  return Math.min(100, Math.floor((p.done / p.total) * 100));
});

const found = computed(() => (stage.value === 'done' ? total.value : (progress.value?.found_bytes ?? 0)));
const counted = useCountUp(() => found.value);
// The finished figure shows at once: the results open before a count-up would end.
const foundShown = computed(() => (stage.value === 'done' ? total.value : Math.round(counted.value)));
const ringText = computed(() =>
  t('scanning.ringValue', { percent: percent.value, size: formatEstimate(found.value) }),
);

/** The line under the ring: the folder being read, or the thing being checked. */
const statusText = computed(() => {
  if (scanned.finishing.value) {
    return scanned.finishing.value;
  }
  const place = scanned.current.value;
  if (!place) {
    return t('scanning.statusGeneric');
  }
  return place.root
    ? t('scanning.statusIn', { root: formatPath(place.root) })
    : t('scanning.status', { label: place.label });
});

/** The ring's state; `empty` and `error` have no ring. */
const orbState = computed(() =>
  stage.value === 'empty' || stage.value === 'error' ? 'stopped' : stage.value,
);

/** After Stop the finished rows keep their tick; the others say nothing more. */
const rows = computed(() =>
  stage.value === 'stopping' || stage.value === 'stopped'
    ? scanned.rows.value.map((row) =>
        row.state === 'done' ? row : { ...row, state: 'idle' as const, bytes: null },
      )
    : scanned.rows.value,
);

useToolbarText(() => {
  switch (stage.value) {
    case 'scanning':
      return {
        title: t('scanning.toolbarTitle'),
        subtitle: t('scanning.toolbarStatus', { percent: percent.value, status: statusText.value }),
      };
    case 'stopping':
      return { title: t('scanning.toolbarTitle'), subtitle: t('scanning.stopping') };
    case 'stopped':
      return { title: t('scanning.stoppedTitle'), subtitle: t('scanning.stoppedBody') };
    case 'done':
      return { title: t('scanning.finishedTitle'), subtitle: t('scanning.opening') };
    case 'empty':
      return { title: t('scanning.finishedTitle') };
    case 'error':
      return { title: t('scanning.errorTitle') };
  }
});

function showResults(items: ScanView['items'], scannedAt: number | null): void {
  flow.setItems(items as ConsumerItem[], scannedAt);
  flow.setPhase('results');
}

function finish(result: ScanView): void {
  if (result.items.length === 0) {
    // Nothing to show on Results: stay here, with the flow back at its start.
    flow.reset();
    stage.value = 'empty';
    return;
  }
  total.value = result.items.reduce((sum, item) => sum + item.bytes_reclaimable, 0);
  scanned.finish(result.items);
  stage.value = 'done';
  showResults(result.items, Date.now());
  openResults = setTimeout(() => void router.push('/results'), DONE_HOLD_MS);
}

function fail(err: unknown): void {
  const message = formatApiError(err, t('error.unknown'));
  errorMessage.value = message;
  stage.value = 'error';
  flow.setError(message);
}

async function scan(): Promise<void> {
  const started = {};
  run = started;
  stage.value = 'scanning';
  errorMessage.value = '';
  lastResults.value = null;
  scanned.reset();
  progress.value = null;
  flow.setError(null);
  flow.setProgress(null);
  flow.setPhase('scanning');
  try {
    const result = await scanStream((p) => {
      // After Stop the ring and the list stay as they were.
      if (run !== started || stage.value !== 'scanning') {
        return;
      }
      progress.value = p;
      flow.setProgress(p);
      scanned.track(p);
    });
    if (run !== started) {
      return;
    }
    run = null;
    // A scan that finished before Stop reached it was saved: show it.
    finish(result);
  } catch (err) {
    if (run !== started) {
      return;
    }
    run = null;
    // `stage` changes while the scan runs (Stop); read it fresh.
    if ((stage.value as Stage) === 'stopping') {
      await showStopped();
      return;
    }
    fail(err);
  }
}

/** The engine stopped: offer the saved scan, if any, or a new one. */
async function showStopped(): Promise<void> {
  flow.reset();
  try {
    const saved = await lastScan();
    lastResults.value = saved && saved.items.length > 0 ? saved : null;
  } catch {
    lastResults.value = null;
  }
  if (stage.value === 'stopping') {
    stage.value = 'stopped';
  }
}

/** Tells the backend to drop the running scan; a late result is still handled by `scan`. */
function requestCancel(): void {
  // Best effort: when it fails the scan simply finishes and is shown.
  scanCancel().catch(() => undefined);
}

/** Stop (button or Esc): the engine stops and saves nothing from this scan. */
function stop(): void {
  if (stage.value !== 'scanning' || run === null) {
    return;
  }
  stage.value = 'stopping';
  requestCancel();
}

function seeLastResults(): void {
  const saved = lastResults.value;
  if (!saved) {
    return;
  }
  showResults(saved.items, null);
  // A saved scan does not carry its time; the overview knows it.
  void getOverview().then(
    (overview) => {
      const at = overview?.latest_scan?.created_at;
      if (at !== undefined) flow.setScannedAt(at);
    },
    () => undefined,
  );
  void router.push('/results');
}

function goHome(): void {
  flow.reset();
  void router.push('/');
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && stage.value === 'scanning') {
    event.preventDefault();
    stop();
  }
}

onMounted(() => {
  window.addEventListener('keydown', onKeydown);
  void scan();
});

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown);
  clearTimeout(openResults);
  // Leaving mid-scan stops it, so the previous scan stays the latest one.
  if (run !== null) {
    run = null;
    requestCancel();
  }
});
</script>

<template>
  <div v-if="stage === 'empty'" class="flex h-full items-center justify-center p-page" data-view="scanning">
    <div data-part="empty">
      <EmptyState :title="t('scanning.emptyTitle')" :body="t('scanning.emptyBody')" icon="check-circle">
        <template #action>
          <Button variant="primary" data-action="back" @click="goHome">{{ t('scanning.back') }}</Button>
        </template>
      </EmptyState>
    </div>
  </div>

  <div v-else-if="stage === 'error'" class="h-full p-page" data-view="scanning">
    <StateBlock
      kind="error"
      :title="t('scanning.errorTitle')"
      :message="errorMessage"
      :retry-label="t('scanning.retry')"
      @retry="scan"
    />
  </div>

  <!-- The same column as Smart Scan, so the Scan button turns into the ring where it sits. -->
  <ScanColumn v-else data-view="scanning">
    <template #disk>
      <DiskSpaceCard
        v-if="flow.state.disk && flow.state.disk.total_bytes > 0"
        :disk="flow.state.disk"
        :found-so-far="found"
      />
    </template>

    <template #orb>
      <ScanOrb :state="orbState" :progress="percent" :found="formatEstimate(foundShown)" :value-text="ringText" />
    </template>

    <template #hint>
      <p v-if="stage === 'scanning'" class="flex max-w-full min-w-0 items-center gap-1.5" role="status">
        <Icon name="spinner" :size="14" spin class="text-accent" />
        <span class="truncate" data-part="status">{{ statusText }}</span>
      </p>
      <p v-else-if="stage === 'stopping'" class="flex items-center gap-1.5" role="status" data-part="stopping">
        <Icon name="spinner" :size="14" spin />
        {{ t('scanning.stopping') }}
      </p>
      <div
        v-else-if="stage === 'stopped'"
        class="kx-rise flex flex-wrap items-center justify-center gap-x-3 gap-y-2"
        data-part="stopped"
      >
        <p role="status">{{ lastResults ? t('scanning.stoppedKept') : t('scanning.stoppedNone') }}</p>
        <div class="flex gap-2">
          <Button v-if="lastResults" size="sm" data-action="see-last" @click="seeLastResults">
            {{ t('scanning.seeLast') }}
          </Button>
          <Button size="sm" variant="primary" data-action="scan-again" @click="scan">
            {{ t('scanning.again') }}
          </Button>
        </div>
      </div>
      <p v-else class="kx-rise flex items-center gap-1.5 text-text" role="status" data-part="done">
        <Icon name="check" :size="14" class="text-ok" />
        {{ t('scanning.done', { size: formatEstimate(total) }) }}
      </p>
    </template>

    <CategoryList class="scan-rows" :title="t('scanning.lookingIn')" :rows="rows" />

    <!-- The toolbar names the scan; Stop sits there too. -->
    <ToolbarActions v-if="stage === 'scanning' || stage === 'stopping'">
      <Button v-if="stage === 'scanning'" data-action="cancel" @click="stop">
        <Icon name="stop" :size="14" />
        {{ t('scanning.stop') }}
      </Button>
      <Button v-else data-action="cancel" disabled loading>
        {{ t('scanning.stoppingButton') }}
      </Button>
    </ToolbarActions>
  </ScanColumn>
</template>

<style scoped>
/* A row's new status springs in as the scan reaches it, and again as it finishes.
   Two names, so the second change starts a new animation. */
.scan-rows :deep(li[data-state='scanning'] [data-part='category-status']) {
  animation: row-reached var(--kx-duration-spring) var(--kx-spring) backwards;
}
.scan-rows :deep(li[data-state='done'] [data-part='category-status']) {
  animation: row-done var(--kx-duration-spring) var(--kx-spring) backwards;
}
@keyframes row-reached {
  from {
    opacity: 0;
    transform: translateX(8px);
  }
}
@keyframes row-done {
  from {
    opacity: 0;
    transform: translateX(8px);
  }
}
</style>
