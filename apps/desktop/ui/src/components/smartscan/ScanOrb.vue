<script setup lang="ts">
// The Scan button and the progress ring are one element: when a scan starts
// the filled disc shrinks away on a spring while the ring settles in at the
// same place and size. Smart Scan shows it idle; Scanning shows the rest.
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { t } from '../../i18n';

export type ScanOrbState = 'idle' | 'scanning' | 'stopping' | 'stopped' | 'done';

const props = withDefaults(
  defineProps<{
    state?: ScanOrbState;
    /** Progress from 0 to 100. The arc follows it at once, without easing, so it never lags. */
    progress?: number;
    /** The large figure inside the ring, e.g. `~12.4 GB`. */
    found?: string;
    /** The small line under it; by default the percentage and "found". */
    caption?: string;
    /** Read out instead of the bare percentage. */
    valueText?: string;
    /**
     * A ring that mounts already running starts as the button and morphs, so
     * the change shows when Scanning replaces Smart Scan.
     */
    morphIn?: boolean;
  }>(),
  { state: 'idle', progress: 0, found: '', caption: undefined, valueText: undefined, morphIn: true },
);

const emit = defineEmits<{ scan: [] }>();

const RADIUS = 62;
const CIRCUMFERENCE = 2 * Math.PI * RADIUS;

const idle = computed(() => props.state === 'idle');
const percent = computed(() => Math.round(Math.min(100, Math.max(0, props.progress))));
const offset = computed(
  () => CIRCUMFERENCE * (1 - Math.min(100, Math.max(0, props.progress)) / 100),
);

/** False for the first frame of a ring that morphs in, so the button is painted first. */
const entered = ref(!props.morphIn || props.state === 'idle');
let frame = 0;
onMounted(() => {
  if (entered.value) return;
  frame = requestAnimationFrame(() => {
    frame = requestAnimationFrame(() => {
      entered.value = true;
    });
  });
});
onBeforeUnmount(() => cancelAnimationFrame(frame));

const ring = computed(() => !idle.value && entered.value);
</script>

<template>
  <div class="orb" :class="{ 'is-ring': ring }" data-part="scan-orb" :data-state="state">
    <svg class="orb-ring" viewBox="0 0 132 132" aria-hidden="true">
      <circle class="orb-track" cx="66" cy="66" :r="RADIUS" />
      <!-- Round caps would still draw a dot at 0 %. -->
      <circle
        class="orb-arc"
        cx="66"
        cy="66"
        :r="RADIUS"
        :stroke-dasharray="CIRCUMFERENCE"
        :stroke-dashoffset="offset"
        :opacity="progress > 0 ? 1 : 0"
        data-part="ring-arc"
      />
    </svg>
    <div
      class="orb-read"
      :role="idle ? undefined : 'progressbar'"
      :aria-hidden="idle ? 'true' : undefined"
      :aria-label="idle ? undefined : t('scanning.ringLabel')"
      :aria-valuemin="idle ? undefined : 0"
      :aria-valuemax="idle ? undefined : 100"
      :aria-valuenow="idle ? undefined : percent"
      :aria-valuetext="idle ? undefined : valueText"
      data-part="orb-readout"
    >
      <slot>
        <span class="text-[22px] leading-7 font-semibold tracking-[-0.02em] tabular-nums" data-part="orb-found">
          {{ found }}
        </span>
        <span class="text-caption text-subtle tabular-nums" data-part="orb-caption">
          {{ caption ?? t('smartScan.orb.found', { percent }) }}
        </span>
      </slot>
    </div>
    <button
      type="button"
      class="orb-button"
      :disabled="!idle"
      :aria-hidden="idle ? undefined : 'true'"
      data-action="scan"
      @click="emit('scan')"
    >
      {{ t('smartScan.scanButton') }}
    </button>
  </div>
</template>

<style scoped>
.orb {
  position: relative;
  width: 132px;
  height: 132px;
  flex-shrink: 0;
  user-select: none;
}

.orb-button {
  position: absolute;
  inset: 0;
  border-radius: 50%;
  background: var(--kx-accent);
  box-shadow:
    0 1px 2px rgb(0 0 0 / 0.2),
    inset 0 1px 0 rgb(255 255 255 / 0.18);
  color: var(--kx-accent-fg);
  font-size: 19px;
  font-weight: 600;
  letter-spacing: -0.01em;
  transition:
    transform var(--kx-duration-spring) var(--kx-spring),
    opacity 350ms var(--kx-ease),
    background-color var(--kx-duration-fade) var(--kx-ease);
}
.orb-button:enabled:hover {
  background: var(--kx-accent-hover);
}
.orb-button:enabled:active {
  transform: scale(0.96);
  transition-duration: var(--kx-duration-snap), 350ms, var(--kx-duration-fade);
  transition-timing-function: var(--kx-spring-snap), var(--kx-ease), var(--kx-ease);
}

.orb-ring {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  fill: none;
  stroke-width: 8;
  opacity: 0;
  transform: rotate(-90deg) scale(0.86);
  transition:
    transform var(--kx-duration-spring) var(--kx-spring),
    opacity 300ms var(--kx-ease) 80ms;
}
.orb-track {
  stroke: var(--kx-surface-3);
}
.orb-arc {
  stroke: var(--kx-accent);
  stroke-linecap: round;
  transition: stroke 300ms var(--kx-ease);
}

.orb-read {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  color: var(--kx-text);
  opacity: 0;
  transition: opacity 250ms var(--kx-ease) 100ms;
}

.is-ring .orb-button {
  opacity: 0;
  transform: scale(0.78);
  pointer-events: none;
}
.is-ring .orb-ring {
  opacity: 1;
  transform: rotate(-90deg);
}
.is-ring .orb-read {
  opacity: 1;
}

[data-state='stopping'] .orb-arc,
[data-state='stopped'] .orb-arc {
  stroke: var(--kx-subtle);
}
</style>
