<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { formatEstimate, formatPath } from '../../format';
import { t } from '../../i18n';
import type { Place } from './places';
import ScanSpinner from './ScanSpinner.vue';

const props = defineProps<{
  places: Place[];
  /** The scan stopped: nothing spins any more. */
  stopped?: boolean;
}>();

const list = ref<HTMLElement | null>(null);
/** Follow the current row only while the user has not scrolled away from it. */
let follow = true;

const activeKey = computed(() => props.places.find((place) => place.state === 'active')?.key);

function activeRow(): HTMLElement | null {
  return list.value?.querySelector<HTMLElement>('[data-state="active"]') ?? null;
}

function onScroll(): void {
  const box = list.value;
  const row = activeRow();
  if (box && row) {
    follow =
      row.offsetTop >= box.scrollTop - 4 &&
      row.offsetTop + row.offsetHeight <= box.scrollTop + box.clientHeight + 4;
  }
}

// Keep the place being checked in view, with the next one showing under it.
watch(activeKey, async () => {
  await nextTick();
  const box = list.value;
  const row = activeRow();
  if (box && row && follow) {
    box.scrollTop = Math.max(0, row.offsetTop + 2 * row.offsetHeight - box.clientHeight);
  }
});

// A new scan starts the list over, following again.
watch(
  () => props.places.length,
  (length) => {
    if (length === 0) {
      follow = true;
    }
  },
);

function fullName(place: Place): string {
  return place.root
    ? t('scanning.placeIn', { label: place.label, root: formatPath(place.root) })
    : place.label;
}

/** Rows come in one after another; the ones far down arrive together. */
function delay(index: number): string {
  return `${Math.min(index, 8) * 35}ms`;
}
</script>

<template>
  <div
    ref="list"
    class="relative min-h-0 overflow-y-auto rounded-card border border-line bg-surface"
    data-part="places"
    @scroll="onScroll"
  >
    <ul class="list-none">
      <li
        v-for="(place, index) in places"
        :key="place.key"
        class="place kx-rise relative flex h-[46px] items-center gap-[11px] px-3.5"
        :style="{ animationDelay: delay(index) }"
        :data-state="place.state"
      >
        <span class="flex min-w-0 flex-1 flex-col leading-tight" :title="fullName(place)">
          <span
            class="truncate text-body transition-colors duration-fade"
            :class="place.state === 'queued' ? 'text-subtle' : 'text-text'"
            data-part="place-label"
          >
            {{ place.label }}
          </span>
          <span v-if="place.root" class="truncate text-caption text-subtle" data-part="place-root">
            {{ formatPath(place.root) }}
          </span>
        </span>

        <span
          :key="place.state"
          class="place-status flex shrink-0 items-center gap-1.5 text-[12px] whitespace-nowrap tabular-nums"
          :class="place.state === 'done' && place.bytes > 0 ? 'text-text' : 'text-subtle'"
        >
          <template v-if="place.state === 'done'">
            <svg class="place-check size-3.5 text-ok" viewBox="0 0 16 16" aria-hidden="true">
              <path
                d="M3.2 8.6 6.4 11.6 12.8 4.6"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
                pathLength="24"
              />
            </svg>
            <span class="sr-only">{{ t('scanning.placeDone') }}</span>
            <span data-part="place-size">
              {{ place.bytes > 0 ? formatEstimate(place.bytes) : t('scanning.placeNothing') }}
            </span>
          </template>
          <template v-else-if="place.state === 'active' && !stopped">
            <ScanSpinner />
            <span data-part="place-size">{{ t('scanning.placeScanning') }}</span>
          </template>
          <span v-else data-part="place-size">
            {{ place.state === 'active' ? t('scanning.placeStopped') : t('scanning.placeQueued') }}
          </span>
        </span>
      </li>
    </ul>
  </div>
</template>

<style scoped>
/* Hairline between rows, inset like a grouped list. */
.place + .place::before {
  content: '';
  position: absolute;
  top: 0;
  right: 0;
  left: 14px;
  height: 1px;
  background: var(--kx-line);
}
/* A row's new status springs in; the tick draws itself. */
.place-status {
  animation: place-status-in var(--kx-duration-snap) var(--kx-spring-snap) backwards;
}
.place-check path {
  stroke-dasharray: 24;
  animation: place-check-draw 350ms var(--kx-ease-out) both;
}
@keyframes place-status-in {
  from {
    opacity: 0;
    transform: translateX(6px);
  }
}
@keyframes place-check-draw {
  from {
    stroke-dashoffset: 24;
  }
}

@media (prefers-reduced-motion: reduce) {
  .place-status {
    animation-name: place-status-fade;
    animation-duration: var(--kx-duration-fade) !important;
  }
}
@keyframes place-status-fade {
  from {
    opacity: 0;
  }
}
</style>
