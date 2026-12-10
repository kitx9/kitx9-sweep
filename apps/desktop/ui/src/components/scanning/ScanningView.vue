<script setup lang="ts">
import { Ban, Check, LoaderCircle, Sparkles } from 'lucide-vue-next';
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import { useRouter } from 'vue-router';
import {
  lastScan,
  scanCancel,
  scanStream,
  type ConsumerItem,
  type ScanProgress,
} from '../../api/consumer';
import { formatApiError } from '../../api/errors';
import type { ScanView } from '../../api/types.gen';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { useToolbarText } from '../../composables/useToolbar';
import { formatPath, formatSize } from '../../format';
import { t } from '../../i18n';
import Badge from '../ui/Badge.vue';
import Button from '../ui/Button.vue';
import EmptyState from '../ui/EmptyState.vue';
import StateBlock from '../StateBlock.vue';
import ToolbarActions from '../shell/ToolbarActions.vue';
import ProgressRing from './ProgressRing.vue';

/** `stopping`: Stop was pressed and the engine is winding down; `stopped`: it
 * did, and nothing from this scan was saved. */
type Stage = 'scanning' | 'stopping' | 'stopped' | 'empty' | 'error';

/** A place the scan checks, with the bytes it found there (an estimate). */
interface Place {
  key: string;
  label: string;
  /** The project folder, for project build folders. */
  root: string | null;
  bytes: number;
  /** `done`: a later place has been reported since, so the row shows a tick. */
  state: 'queued' | 'active' | 'done';
}

const router = useRouter();
const flow = useCleanFlow();

const stage = ref<Stage>('scanning');
// While the scan runs the toolbar names it; afterwards the screen's own heading does.
useToolbarText(() =>
  stage.value === 'scanning' || stage.value === 'stopping' ? { title: t('scanning.title') } : {},
);
const errorMessage = ref('');
const places = reactive<Place[]>([]);
/** The place reported last; the places reported before it are ticked. */
const current = ref<Place | null>(null);
const placeList = ref<HTMLElement | null>(null);
/** `found_bytes` of the previous event: the difference is what the reported place found. */
let foundSoFar = 0;
/** The scan that may still write; `null` once it settled or the view went away. */
let run: object | null = null;
/** The saved scan a stopped scan left in place; `null` when there is none. */
const lastResults = ref<ScanView | null>(null);
/** Follow the current row only while the user has not scrolled away from it. */
let follow = true;

const progress = computed(() => flow.state.progress);
const percent = computed(() => {
  const p = progress.value;
  if (!p || p.total <= 0) {
    return 0;
  }
  return Math.min(100, Math.floor((p.done / p.total) * 100));
});

function sizeText(bytes: number): string {
  return t('scanning.foundSize', { size: formatSize(bytes) });
}

const foundText = computed(() => sizeText(progress.value?.found_bytes ?? 0));
const ringText = computed(() =>
  t('scanning.ringValue', { percent: percent.value, size: foundText.value }),
);
const statusText = computed(() => {
  const place = current.value;
  if (!place) {
    return t('scanning.statusGeneric');
  }
  return place.root
    ? t('scanning.statusIn', { label: place.label, root: formatPath(place.root) })
    : t('scanning.status', { label: place.label });
});

function placeName(place: Place): string {
  return place.root
    ? t('scanning.placeIn', { label: place.label, root: formatPath(place.root) })
    : place.label;
}

function placeText(place: Place): string {
  if (place.state === 'queued') {
    return '';
  }
  if (place.state === 'active') {
    return t('scanning.placeScanning');
  }
  return place.bytes > 0 ? sizeText(place.bytes) : t('scanning.placeNothing');
}

/** The row of a place, added as queued when the list does not have it yet. */
function placeRow(label: string, root: string | null): Place {
  const key = `${root ?? ''}\n${label}`;
  let place = places.find((candidate) => candidate.key === key);
  if (!place) {
    places.push({ key, label, root, bytes: 0, state: 'queued' });
    place = places[places.length - 1];
  }
  return place;
}

/** Adds one progress event to the list of places. */
function trackPlace(p: ScanProgress): void {
  const gained = Math.max(0, p.found_bytes - foundSoFar);
  foundSoFar = p.found_bytes;
  // The first update names every place to come.
  for (const next of p.places ?? []) {
    placeRow(next.label.trim(), next.root ?? null);
  }
  const label = p.current_label.trim();
  if (!label) {
    return;
  }
  const place = placeRow(label, p.current_root ?? null);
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

function currentRow(): HTMLElement | null {
  return placeList.value?.querySelector<HTMLElement>('[data-state="active"]') ?? null;
}

function onPlaceListScroll(): void {
  const list = placeList.value;
  const row = currentRow();
  if (list && row) {
    follow =
      row.offsetTop >= list.scrollTop - 4 &&
      row.offsetTop + row.offsetHeight <= list.scrollTop + list.clientHeight + 4;
  }
}

// Keep the place being checked in view, with the next one showing under it.
watch(current, async () => {
  await nextTick();
  const list = placeList.value;
  const row = currentRow();
  if (list && row && follow) {
    list.scrollTop = Math.max(0, row.offsetTop + 2 * row.offsetHeight - list.clientHeight);
  }
});

function resetPlaces(): void {
  foundSoFar = 0;
  follow = true;
  places.splice(0);
  current.value = null;
}

function finish(result: ScanView): void {
  if (result.items.length === 0) {
    // Nothing to show on Results: stay here, with the flow back at its start.
    flow.reset();
    stage.value = 'empty';
    return;
  }
  flow.setItems(result.items as ConsumerItem[]);
  flow.setPhase('results');
  void router.push('/results');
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
  resetPlaces();
  flow.setError(null);
  flow.setProgress(null);
  flow.setPhase('scanning');
  try {
    const result = await scanStream((p) => {
      // After Stop the ring and the list stay as they were.
      if (run !== started || stage.value !== 'scanning') {
        return;
      }
      flow.setProgress(p);
      trackPlace(p);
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
  flow.setItems(saved.items as ConsumerItem[]);
  flow.setPhase('results');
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
  // Leaving mid-scan stops it, so the previous scan stays the latest one.
  if (run !== null) {
    run = null;
    requestCancel();
  }
});
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-4 p-page" data-view="scanning">
    <template v-if="stage === 'scanning' || stage === 'stopping'">
      <!-- The toolbar names the scan; Stop sits there too. -->
      <ToolbarActions>
        <Button v-if="stage === 'scanning'" data-action="cancel" @click="stop">
          <Ban class="size-3.5" :stroke-width="1.75" aria-hidden="true" />
          {{ t('scanning.stop') }}
        </Button>
        <Button v-else data-action="cancel" disabled loading>
          {{ t('scanning.stoppingButton') }}
        </Button>
      </ToolbarActions>

      <div class="h-1.5 overflow-hidden rounded-full bg-surface-3" aria-hidden="true">
        <div
          class="h-full rounded-full bg-accent transition-[width] duration-[1600ms] ease-native-out motion-reduce:transition-none"
          :style="{ width: `${percent}%` }"
        />
      </div>

      <div class="flex min-h-0 flex-1 flex-wrap items-center justify-center gap-x-16 gap-y-8">
        <div
          class="flex flex-col items-center gap-5"
          :class="stage === 'stopping' ? 'opacity-55 grayscale' : ''"
          data-part="ring"
        >
          <ProgressRing :value="percent" :label="t('scanning.ringLabel')" :value-text="ringText">
            <div class="flex items-baseline gap-0.5 leading-none">
              <span class="text-[64px] font-light tracking-[-0.03em] text-text" data-part="percent">
                {{ percent }}
              </span>
              <span class="text-[34px] font-light text-subtle">%</span>
            </div>
            <div class="flex items-center gap-1.5 text-body text-muted">
              <Badge data-part="found">
                <span class="text-body font-semibold text-text">{{ foundText }}</span>
              </Badge>
              <span>{{ t('scanning.found') }}</span>
            </div>
          </ProgressRing>
          <div
            v-if="stage === 'stopping'"
            class="flex max-w-[260px] flex-col items-center gap-1 text-center"
            role="status"
            data-part="stopping"
          >
            <span class="text-body font-semibold text-text">{{ t('scanning.stopping') }}</span>
            <span class="text-[12px] text-muted">{{ t('scanning.stoppingBody') }}</span>
          </div>
          <p
            v-else
            class="flex max-w-[260px] items-center gap-2 text-[12px] text-muted"
            role="status"
            data-part="status"
          >
            <LoaderCircle
              class="size-3 shrink-0 animate-spin text-accent motion-reduce:animate-none"
              :stroke-width="1.75"
              aria-hidden="true"
            />
            <span class="truncate">{{ statusText }}</span>
          </p>
        </div>

        <section
          class="w-[360px] max-w-full overflow-hidden rounded-card border border-line bg-surface"
          :aria-label="t('scanning.lookingIn')"
        >
          <h2 class="px-3.5 py-2.5 text-caption font-semibold text-subtle">
            {{ t('scanning.lookingIn') }}
          </h2>
          <div
            ref="placeList"
            class="relative max-h-[17.5rem] overflow-y-auto"
            data-part="places"
            @scroll="onPlaceListScroll"
          >
            <ul>
              <li
                v-for="place in places"
                :key="place.key"
                class="flex min-h-[34px] items-center gap-2.5 border-t border-line px-3.5 py-1 text-body"
                :class="place.state === 'queued' ? 'text-subtle' : 'text-text'"
                :data-state="place.state"
              >
                <Check
                  v-if="place.state === 'done'"
                  class="size-3.5 shrink-0 text-ok"
                  :stroke-width="2"
                  aria-hidden="true"
                />
                <LoaderCircle
                  v-else-if="place.state === 'active'"
                  class="size-3.5 shrink-0 animate-spin text-accent motion-reduce:animate-none"
                  :stroke-width="1.75"
                  aria-hidden="true"
                />
                <span v-else class="grid size-3.5 shrink-0 place-items-center" aria-hidden="true">
                  <span class="size-[5px] rounded-full bg-line-strong" />
                </span>
                <span v-if="place.state === 'done'" class="sr-only">{{ t('scanning.placeDone') }}</span>
                <span v-else-if="place.state === 'queued'" class="sr-only">{{ t('scanning.placeQueued') }}</span>
                <span class="min-w-0 flex-1 truncate" :title="placeName(place)" data-part="place-label">{{ placeName(place) }}</span>
                <span class="shrink-0 text-muted tabular-nums" data-part="place-size">{{ placeText(place) }}</span>
              </li>
            </ul>
          </div>
        </section>
      </div>
    </template>

    <div
      v-else-if="stage === 'stopped'"
      class="flex min-h-0 flex-1 items-center justify-center"
      data-part="stopped"
    >
      <div class="flex max-w-[420px] flex-col items-start gap-2.5" role="status">
        <h2 class="text-[15px] font-semibold text-text">{{ t('scanning.stoppedTitle') }}</h2>
        <p class="text-body text-muted">
          {{ lastResults ? t('scanning.stoppedBody') : t('scanning.stoppedBodyNone') }}
        </p>
        <div class="mt-1 flex gap-2">
          <Button v-if="lastResults" data-action="see-last" @click="seeLastResults">
            {{ t('scanning.seeLast') }}
          </Button>
          <Button variant="primary" data-action="scan-again" @click="scan">
            {{ t('scanning.again') }}
          </Button>
        </div>
      </div>
    </div>

    <div
      v-else-if="stage === 'empty'"
      class="flex min-h-0 flex-1 items-center justify-center"
      data-part="empty"
    >
      <EmptyState :title="t('scanning.emptyTitle')" :body="t('scanning.emptyBody')" :icon="Sparkles">
        <template #action>
          <Button variant="primary" data-action="back" @click="goHome">{{ t('scanning.back') }}</Button>
        </template>
      </EmptyState>
    </div>

    <StateBlock
      v-else
      kind="error"
      :title="t('scanning.errorTitle')"
      :message="errorMessage"
      :retry-label="t('scanning.retry')"
      @retry="scan"
    />
  </div>
</template>
