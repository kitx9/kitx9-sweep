<script setup lang="ts">
import { CircleCheck, LoaderCircle, Sparkles } from 'lucide-vue-next';
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import { useRouter } from 'vue-router';
import { scanStream, type ConsumerItem, type ScanProgress } from '../../api/consumer';
import { formatApiError } from '../../api/errors';
import type { ScanView } from '../../api/types.gen';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { formatDecimalBytes } from '../../format';
import { t } from '../../i18n';
import Badge from '../ui/Badge.vue';
import Button from '../ui/Button.vue';
import EmptyState from '../ui/EmptyState.vue';
import StateBlock from '../StateBlock.vue';
import ProgressRing from './ProgressRing.vue';

type Stage = 'scanning' | 'empty' | 'error';

/** A place the scan reported, with the bytes it found there (an estimate). */
interface Place {
  label: string;
  bytes: number;
  /** A later place has been reported since, so the row shows a tick. */
  done: boolean;
}

const router = useRouter();
const flow = useCleanFlow();

const stage = ref<Stage>('scanning');
const errorMessage = ref('');
const places = reactive<Place[]>([]);
/** The place reported last; the rows before it are ticked. */
const current = ref<Place | null>(null);
const placeList = ref<HTMLElement | null>(null);
/** `found_bytes` of the previous event: the difference is what the reported place found. */
let foundSoFar = 0;
/** The scan that may still write; `null` once it was stopped or the view went away. */
let run: object | null = null;
/** Follow new rows only while the user has not scrolled up in the list. */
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
  return t('scanning.foundSize', { size: formatDecimalBytes(bytes) });
}

const foundText = computed(() => sizeText(progress.value?.found_bytes ?? 0));
const ringText = computed(() =>
  t('scanning.ringValue', { percent: percent.value, size: foundText.value }),
);
const statusText = computed(() =>
  current.value
    ? t('scanning.status', { label: current.value.label })
    : t('scanning.statusGeneric'),
);

function placeText(place: Place): string {
  if (!place.done) {
    return t('scanning.placeScanning');
  }
  return place.bytes > 0 ? sizeText(place.bytes) : t('scanning.placeNothing');
}

/** Adds one progress event to the list of places. */
function trackPlace(p: ScanProgress): void {
  const gained = Math.max(0, p.found_bytes - foundSoFar);
  foundSoFar = p.found_bytes;
  const label = p.current_label.trim();
  if (!label) {
    return;
  }
  let place = places.find((candidate) => candidate.label === label);
  if (!place) {
    places.push({ label, bytes: 0, done: false });
    place = places[places.length - 1];
  }
  place.bytes += gained;
  // Reported again after a later place: it keeps its tick, so rows never flicker.
  if (place.done) {
    return;
  }
  const previous = current.value;
  if (previous && previous !== place) {
    previous.done = true;
  }
  current.value = place;
}

function onPlaceListScroll(): void {
  const list = placeList.value;
  if (list) {
    follow = list.scrollTop + list.clientHeight >= list.scrollHeight - 4;
  }
}

// A new row is the place being checked: keep it in view.
watch(current, async () => {
  await nextTick();
  if (placeList.value && follow) {
    placeList.value.scrollTop = placeList.value.scrollHeight;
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
  resetPlaces();
  flow.setError(null);
  flow.setProgress(null);
  flow.setPhase('scanning');
  try {
    const result = await scanStream((p) => {
      if (run !== started) {
        return;
      }
      flow.setProgress(p);
      trackPlace(p);
    });
    if (run !== started) {
      return;
    }
    finish(result);
  } catch (err) {
    if (run !== started) {
      return;
    }
    fail(err);
  }
}

/** Leaves the scan. It may still finish in the background; its result is ignored. */
function stop(): void {
  run = null;
  flow.reset();
  void router.push('/');
}

onMounted(() => void scan());

onBeforeUnmount(() => {
  run = null;
});
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-4 p-page" data-view="scanning">
    <template v-if="stage === 'scanning'">
      <div class="flex items-center gap-4">
        <h1 class="mr-auto text-[22px] leading-tight font-bold tracking-tight text-text">
          {{ t('scanning.title') }}
        </h1>
        <Button data-action="cancel" @click="stop">{{ t('scanning.stop') }}</Button>
      </div>

      <div class="h-1.5 overflow-hidden rounded-full bg-surface-3" aria-hidden="true">
        <div
          class="h-full rounded-full bg-accent transition-[width] duration-[1600ms] ease-native-out motion-reduce:transition-none"
          :style="{ width: `${percent}%` }"
        />
      </div>

      <div class="flex min-h-0 flex-1 flex-wrap items-center justify-center gap-x-16 gap-y-8">
        <div class="flex flex-col items-center gap-5">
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
          <p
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
          class="flex w-[360px] max-w-full flex-col gap-1.5"
          :aria-label="t('scanning.lookingIn')"
        >
          <h2 class="mb-1.5 text-[12px] font-semibold text-muted">
            {{ t('scanning.lookingIn') }}
          </h2>
          <div
            ref="placeList"
            class="max-h-72 overflow-y-auto"
            data-part="places"
            @scroll="onPlaceListScroll"
          >
            <TransitionGroup tag="ul" name="kx-page" class="flex flex-col gap-1.5">
              <li
                v-for="place in places"
                :key="place.label"
                class="flex items-center gap-3 rounded-card border px-3.5 py-2.5 text-[14px] text-text"
                :class="place.done ? 'border-line bg-surface' : 'border-transparent bg-surface-3'"
                :data-state="place.done ? 'done' : 'active'"
              >
                <CircleCheck
                  v-if="place.done"
                  class="size-5 shrink-0 text-ok"
                  :stroke-width="1.75"
                  aria-hidden="true"
                />
                <LoaderCircle
                  v-else
                  class="size-5 shrink-0 animate-spin text-accent motion-reduce:animate-none"
                  :stroke-width="1.75"
                  aria-hidden="true"
                />
                <span v-if="place.done" class="sr-only">{{ t('scanning.placeDone') }}</span>
                <span class="min-w-0 flex-1 truncate" data-part="place-label">{{ place.label }}</span>
                <span class="shrink-0" data-part="place-size">{{ placeText(place) }}</span>
              </li>
            </TransitionGroup>
          </div>
        </section>
      </div>
    </template>

    <div
      v-else-if="stage === 'empty'"
      class="flex min-h-0 flex-1 items-center justify-center"
      data-part="empty"
    >
      <EmptyState :title="t('scanning.emptyTitle')" :body="t('scanning.emptyBody')" :icon="Sparkles">
        <template #action>
          <Button variant="primary" data-action="back" @click="stop">{{ t('scanning.back') }}</Button>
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
