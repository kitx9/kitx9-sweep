<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { useRouter } from 'vue-router';
import { lastScan, scanCancel, scanStream, type ConsumerItem, type ScanProgress } from '../../api/consumer';
import { formatApiError } from '../../api/errors';
import type { ScanView } from '../../api/types.gen';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { useCountUp } from '../../composables/useCountUp';
import { useToolbarText } from '../../composables/useToolbar';
import { formatEstimate, formatPath } from '../../format';
import { t } from '../../i18n';
import ToolbarActions from '../shell/ToolbarActions.vue';
import StateBlock from '../StateBlock.vue';
import Button from '../ui/Button.vue';
import EmptyState from '../ui/EmptyState.vue';
import PlaceList from './PlaceList.vue';
import { usePlaces } from './places';
import ScanRing from './ScanRing.vue';
import ScanSpinner from './ScanSpinner.vue';

/** `stopping`: Stop was pressed and the engine is winding down; `stopped`: it
 * did, and nothing from this scan was saved. `done`: finished, the results
 * open in a moment. */
type Stage = 'scanning' | 'stopping' | 'stopped' | 'done' | 'empty' | 'error';

/** How long the finished ring stays before the results open. */
const DONE_HOLD_MS = 700;

const router = useRouter();
const flow = useCleanFlow();
const places = usePlaces();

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
  if (places.finishing.value) {
    return places.finishing.value;
  }
  const place = places.current.value;
  if (!place) {
    return t('scanning.statusGeneric');
  }
  return place.root
    ? t('scanning.statusIn', { root: formatPath(place.root) })
    : t('scanning.status', { label: place.label });
});

const stoppedView = computed(() => stage.value === 'stopping' || stage.value === 'stopped');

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

function showResults(items: ScanView['items']): void {
  flow.setItems(items as ConsumerItem[]);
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
  places.finishAll();
  stage.value = 'done';
  showResults(result.items);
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
  places.reset();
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
      places.track(p);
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
  showResults(saved.items);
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
  <div class="flex h-full min-h-0 flex-col items-center overflow-y-auto px-10 pt-[22px] pb-6" data-view="scanning">
    <div v-if="stage === 'empty'" class="flex flex-1 items-center justify-center" data-part="empty">
      <EmptyState :title="t('scanning.emptyTitle')" :body="t('scanning.emptyBody')">
        <template #action>
          <Button variant="primary" data-action="back" @click="goHome">{{ t('scanning.back') }}</Button>
        </template>
      </EmptyState>
    </div>

    <div v-else-if="stage === 'error'" class="w-full max-w-[600px]">
      <StateBlock
        kind="error"
        :title="t('scanning.errorTitle')"
        :message="errorMessage"
        :retry-label="t('scanning.retry')"
        @retry="scan"
      />
    </div>

    <template v-else>
      <!-- The toolbar names the scan; Stop sits there too. -->
      <ToolbarActions v-if="stage === 'scanning' || stage === 'stopping'">
        <Button v-if="stage === 'scanning'" data-action="cancel" @click="stop">
          <svg class="size-3" viewBox="0 0 12 12" fill="currentColor" aria-hidden="true">
            <rect x="2" y="2" width="8" height="8" rx="1.75" />
          </svg>
          {{ t('scanning.stop') }}
        </Button>
        <Button v-else data-action="cancel" disabled loading>
          {{ t('scanning.stoppingButton') }}
        </Button>
      </ToolbarActions>

      <div class="flex w-full max-w-[600px] shrink-0 flex-col items-center gap-2.5 pt-1.5">
        <div data-part="ring">
          <ScanRing
            :value="percent"
            :label="t('scanning.ringLabel')"
            :value-text="ringText"
            :stopped="stoppedView"
          >
            <span class="text-[22px] leading-7 font-semibold tracking-[-0.02em] text-text tabular-nums" data-part="found">
              {{ formatEstimate(foundShown) }}
            </span>
            <span class="text-caption text-subtle tabular-nums">
              <span data-part="percent">{{ percent }}</span>% · {{ t('scanning.found') }}
            </span>
          </ScanRing>
        </div>

        <div class="flex min-h-[58px] flex-col items-center gap-2 text-center text-[12px] text-subtle">
          <p v-if="stage === 'scanning'" class="flex max-w-full items-center gap-1.5" role="status">
            <ScanSpinner />
            <span class="truncate" data-part="status">{{ statusText }}</span>
          </p>
          <div v-else-if="stage === 'stopping'" class="flex flex-col items-center gap-1" role="status" data-part="stopping">
            <span class="flex items-center gap-1.5 text-body font-semibold text-text">
              <ScanSpinner />
              {{ t('scanning.stopping') }}
            </span>
            <span>{{ t('scanning.stoppingBody') }}</span>
          </div>
          <div v-else-if="stage === 'stopped'" class="kx-rise flex flex-col items-center gap-2.5" data-part="stopped">
            <p class="text-muted" role="status">
              {{ lastResults ? t('scanning.stoppedKept') : t('scanning.stoppedNone') }}
            </p>
            <div class="flex gap-2">
              <Button v-if="lastResults" data-action="see-last" @click="seeLastResults">
                {{ t('scanning.seeLast') }}
              </Button>
              <Button variant="primary" data-action="scan-again" @click="scan">
                {{ t('scanning.again') }}
              </Button>
            </div>
          </div>
          <p v-else class="kx-rise text-body text-text" role="status" data-part="done">
            {{ t('scanning.done', { size: formatEstimate(total) }) }}
          </p>
        </div>
      </div>

      <section
        v-if="places.places.length > 0"
        class="mt-1 flex min-h-[140px] w-full max-w-[600px] flex-col"
        :aria-label="t('scanning.lookingIn')"
      >
        <h2 class="mx-1 mb-1.5 text-body font-semibold text-text">{{ t('scanning.lookingIn') }}</h2>
        <PlaceList :places="places.places" :stopped="stoppedView" />
      </section>
    </template>
  </div>
</template>
