<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';

/**
 * A continuous progress ring: one accent arc with round caps on a quiet
 * track, drawn from twelve o'clock. The arc eases to every new value, with a
 * longer transition than UI chrome may use because it draws data; it jumps
 * instead under `prefers-reduced-motion`.
 */
const props = withDefaults(
  defineProps<{
    /** Progress from 0 to 100. */
    value: number;
    /** Accessible name of the progress bar. */
    label: string;
    /** Read out instead of the bare percentage, e.g. `786 MB found so far`. */
    valueText?: string;
    /** Outer size in px. */
    size?: number;
  }>(),
  { valueText: undefined, size: 280 },
);

const RADIUS = 104;
/** How long the arc takes to reach a new value. */
const DRAW_MS = 1600;
const REDUCED_MOTION_QUERY = '(prefers-reduced-motion: reduce)';
/** The track's length: the arc is this long at 100 %. */
const CIRCUMFERENCE = 2 * Math.PI * RADIUS;

const shown = computed(() => Math.min(100, Math.max(0, props.value)));
const media =
  typeof window !== 'undefined' && typeof window.matchMedia === 'function'
    ? window.matchMedia(REDUCED_MOTION_QUERY)
    : null;
const reducedMotion = ref(media?.matches ?? false);

function onMotionChange(event: MediaQueryListEvent): void {
  reducedMotion.value = event.matches;
}

const arcStyle = computed(() => ({
  strokeDasharray: CIRCUMFERENCE,
  strokeDashoffset: CIRCUMFERENCE * (1 - shown.value / 100),
  transitionProperty: 'stroke-dashoffset',
  transitionTimingFunction: 'var(--kx-ease-out)',
  transitionDuration: reducedMotion.value ? '0ms' : `${DRAW_MS}ms`,
  // Round caps would still draw a dot at 0 %.
  opacity: shown.value > 0 ? 1 : 0,
}));

onMounted(() => media?.addEventListener('change', onMotionChange));

onBeforeUnmount(() => media?.removeEventListener('change', onMotionChange));
</script>

<template>
  <div
    class="relative"
    :style="{ width: `${size}px`, height: `${size}px` }"
    role="progressbar"
    :aria-label="label"
    aria-valuemin="0"
    aria-valuemax="100"
    :aria-valuenow="Math.round(shown)"
    :aria-valuetext="valueText"
  >
    <svg class="absolute inset-0 size-full" viewBox="0 0 260 260" aria-hidden="true">
      <circle
        class="text-subtle"
        cx="130"
        cy="130"
        :r="RADIUS"
        fill="none"
        stroke="currentColor"
        stroke-opacity="0.14"
        stroke-width="10"
      />
      <circle
        class="text-accent"
        cx="130"
        cy="130"
        :r="RADIUS"
        fill="none"
        stroke="currentColor"
        stroke-width="10"
        stroke-linecap="round"
        transform="rotate(-90 130 130)"
        :style="arcStyle"
        data-part="ring-arc"
      />
    </svg>
    <div class="absolute inset-0 flex flex-col items-center justify-center gap-2.5">
      <slot />
    </div>
  </div>
</template>
