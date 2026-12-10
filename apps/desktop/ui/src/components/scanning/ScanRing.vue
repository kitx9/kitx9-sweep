<script setup lang="ts">
import { computed } from 'vue';

/**
 * The Scan button turned into the progress ring: as it appears, the filled
 * button shrinks away and the track fades in around the same spot. The arc is
 * set straight from the value, with no transition, so it never lags.
 */
const props = defineProps<{
  /** Progress from 0 to 100. */
  value: number;
  /** Accessible name of the progress bar. */
  label: string;
  /** Read out instead of the bare percentage, e.g. `786 MB found so far`. */
  valueText?: string;
  /** Grey arc: the scan is stopping or was stopped. */
  stopped?: boolean;
}>();

const RADIUS = 62;
/** The track's length: the arc is this long at 100 %. */
const CIRCUMFERENCE = 2 * Math.PI * RADIUS;

const shown = computed(() => Math.min(100, Math.max(0, props.value)));
const arcStyle = computed(() => ({
  strokeDasharray: CIRCUMFERENCE,
  strokeDashoffset: CIRCUMFERENCE * (1 - shown.value / 100),
  // Round caps would still draw a dot at 0 %.
  opacity: shown.value > 0 ? 1 : 0,
}));
</script>

<template>
  <div
    class="relative size-[132px] shrink-0"
    role="progressbar"
    :aria-label="label"
    aria-valuemin="0"
    aria-valuemax="100"
    :aria-valuenow="Math.round(shown)"
    :aria-valuetext="valueText"
    :data-stopped="stopped ? 'true' : undefined"
  >
    <span class="scan-ring-button absolute inset-0 rounded-full bg-accent" aria-hidden="true" />
    <svg class="scan-ring-svg absolute inset-0 size-full" viewBox="0 0 132 132" aria-hidden="true">
      <circle cx="66" cy="66" :r="RADIUS" fill="none" stroke="var(--kx-surface-3)" stroke-width="8" />
      <circle
        class="transition-[stroke] duration-fade"
        cx="66"
        cy="66"
        :r="RADIUS"
        fill="none"
        :stroke="stopped ? 'var(--kx-subtle)' : 'var(--kx-accent)'"
        stroke-width="8"
        stroke-linecap="round"
        :style="arcStyle"
        data-part="ring-arc"
      />
    </svg>
    <div class="scan-ring-read absolute inset-0 flex flex-col items-center justify-center">
      <slot />
    </div>
  </div>
</template>

<style scoped>
.scan-ring-svg {
  transform: rotate(-90deg);
  animation: scan-ring-in var(--kx-duration-spring) var(--kx-spring) backwards;
}
.scan-ring-button {
  animation: scan-ring-away var(--kx-duration-spring) var(--kx-spring) both;
}
.scan-ring-read {
  animation: scan-ring-fade 250ms var(--kx-ease) 100ms backwards;
}
@keyframes scan-ring-in {
  from {
    opacity: 0;
    transform: rotate(-90deg) scale(0.86);
  }
}
@keyframes scan-ring-away {
  to {
    opacity: 0;
    transform: scale(0.78);
  }
}
@keyframes scan-ring-fade {
  from {
    opacity: 0;
  }
}

@media (prefers-reduced-motion: reduce) {
  .scan-ring-button {
    display: none;
  }
  .scan-ring-svg {
    animation: scan-ring-fade var(--kx-duration-fade) var(--kx-ease) backwards;
    animation-duration: var(--kx-duration-fade) !important;
  }
}
</style>
