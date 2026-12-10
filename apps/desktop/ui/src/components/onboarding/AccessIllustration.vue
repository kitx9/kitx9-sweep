<script setup lang="ts">
import { useId } from 'vue';
import { iconShapes } from '../icons/icons';

defineProps<{
  /** System Settings is open: the switch stays off and pulses until access arrives. */
  waiting: boolean;
}>();

const id = useId();
const sparkle = iconShapes('sparkles');
</script>

<template>
  <!-- Our own drawing of what to look for: a list of apps where the
       kitx9-sweep switch gets turned on. Decorative; the steps say the same. -->
  <svg
    class="kx-fda-art"
    viewBox="0 0 400 112"
    fill="none"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
    focusable="false"
    data-part="fda-art"
    :data-state="waiting ? 'waiting' : 'demo'"
  >
    <defs>
      <linearGradient :id="`${id}-back`" x1="0" y1="0" x2="0.35" y2="1">
        <stop offset="0" class="back-from" />
        <stop offset="1" class="back-to" />
      </linearGradient>
      <linearGradient :id="`${id}-app`" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" class="app-from" />
        <stop offset="1" class="app-to" />
      </linearGradient>
    </defs>
    <rect width="400" height="112" rx="10" :fill="`url(#${id}-back)`" />

    <!-- The neighbours in the list, faded. -->
    <g v-for="(y, i) in [8, 80]" :key="y" class="neighbour" :transform="`translate(0 ${y})`">
      <rect class="row" x="70" width="260" height="24" rx="7" />
      <rect class="blank" x="80" y="6" width="12" height="12" rx="3.5" />
      <rect class="blank" x="100" y="9" :width="i === 0 ? 68 : 92" height="6" rx="3" />
      <rect class="blank" x="296" y="6" width="22" height="12" rx="6" />
      <circle class="knob" cx="302" cy="12" r="4.5" />
    </g>

    <!-- Our row: the app icon, its name and the switch to flip. -->
    <rect class="row main" x="54" y="37" width="292" height="38" rx="9" />
    <g transform="translate(64 44)">
      <rect width="24" height="24" rx="6.5" :fill="`url(#${id}-app)`" />
      <path class="glyph-line" d="M18.2 10.1A6.6 6.6 0 1 1 10.8 5.9" stroke-width="2.8" />
      <circle class="glyph" cx="12" cy="12.4" r="1.75" />
      <path
        class="glyph"
        d="M16.3 3.2Q16.8 6.1 19.7 6.6 16.8 7.1 16.3 10 15.8 7.1 12.9 6.6 15.8 6.1 16.3 3.2z"
      />
    </g>
    <text class="name" x="98" y="60.2">kitx9-sweep</text>
    <rect class="ring" x="296" y="43" width="40" height="26" rx="13" />
    <rect class="track" x="300" y="47" width="32" height="18" rx="9" />
    <circle class="knob mine" cx="309" cy="56" r="7" />

    <!-- A pointer that comes in and clicks the switch. -->
    <g transform="translate(319 58)">
      <g class="pointer">
        <path class="arrow" d="M0 0v15l4-3.6 2.6 5.8 3.2-1.4-2.6-5.7h5.4z" stroke-width="1.4" />
      </g>
    </g>

    <g class="spark" stroke-width="1.5">
      <g transform="translate(17 22)">
        <path v-for="(shape, i) in sparkle" :key="i" :d="shape.d" />
      </g>
      <g transform="translate(366 66) scale(0.75)">
        <path v-for="(shape, i) in sparkle" :key="i" :d="shape.d" />
      </g>
    </g>
  </svg>
</template>

<style scoped>
.kx-fda-art {
  display: block;
  width: 100%;
  height: auto;
}
.back-from {
  stop-color: color-mix(in srgb, var(--kx-accent) 22%, var(--kx-surface));
}
.back-to {
  stop-color: color-mix(in srgb, var(--kx-accent) 6%, var(--kx-surface));
}
.app-from {
  stop-color: var(--kx-blue);
}
.app-to {
  stop-color: var(--kx-accent-hover);
}
.row {
  fill: color-mix(in srgb, var(--kx-control) 75%, var(--kx-surface));
  stroke: var(--kx-line);
}
.main {
  filter: drop-shadow(0 3px 6px rgb(0 0 0 / 0.14));
}
.neighbour {
  opacity: 0.6;
}
.blank {
  fill: var(--kx-fill-muted);
  opacity: 0.55;
}
.glyph {
  fill: var(--kx-accent-fg);
}
.glyph-line {
  stroke: var(--kx-accent-fg);
}
.name {
  fill: var(--kx-text);
  font-size: 12px;
  font-weight: 500;
}
.knob {
  fill: var(--kx-knob);
  filter: drop-shadow(0 1px 1px rgb(0 0 0 / 0.3));
}
.arrow {
  fill: var(--kx-text);
  stroke: var(--kx-surface);
}
.spark {
  stroke: var(--kx-accent-strong);
  opacity: 0.65;
}

/* The resting picture is "switched on"; the loop shows it being turned on.
   2.8 s: off, the pointer clicks, on, and back. */
.track {
  fill: var(--kx-green);
  animation: kx-fda-track 2.8s infinite;
}
.mine {
  transform: translateX(14px);
  animation: kx-fda-knob 2.8s var(--kx-spring-snap) infinite;
}
.pointer {
  opacity: 0;
  animation: kx-fda-pointer 2.8s var(--kx-ease-out) infinite;
}
.ring {
  stroke: var(--kx-accent-strong);
  stroke-width: 1.5;
  opacity: 0;
  transform-box: fill-box;
  transform-origin: center;
}

/* Waiting: the switch is still off, with a slow ring around it. */
[data-state='waiting'] .track {
  fill: var(--kx-fill-muted);
  animation: none;
}
[data-state='waiting'] .mine {
  transform: none;
  animation: none;
}
[data-state='waiting'] .pointer {
  animation: none;
}
[data-state='waiting'] .ring {
  opacity: 0.8;
  animation: kx-fda-ring 2s var(--kx-ease-out) infinite;
}

@keyframes kx-fda-track {
  0%,
  38%,
  100% {
    fill: var(--kx-fill-muted);
  }
  48%,
  90% {
    fill: var(--kx-green);
  }
}
@keyframes kx-fda-knob {
  0%,
  38%,
  100% {
    transform: none;
  }
  48%,
  90% {
    transform: translateX(14px);
  }
}
@keyframes kx-fda-pointer {
  0% {
    opacity: 0;
    transform: translate(24px, 18px);
  }
  14% {
    opacity: 1;
  }
  34% {
    transform: none;
  }
  39% {
    transform: scale(0.85);
  }
  46% {
    transform: none;
  }
  68% {
    opacity: 1;
  }
  82%,
  100% {
    opacity: 0;
    transform: translate(16px, 14px);
  }
}
@keyframes kx-fda-ring {
  0% {
    opacity: 0.9;
    transform: scale(0.96);
  }
  70%,
  100% {
    opacity: 0;
    transform: scale(1.25);
  }
}

/* No loops: the demo rests switched on, waiting keeps a still ring. */
@media (prefers-reduced-motion: reduce) {
  .track,
  .mine,
  .pointer,
  .ring {
    animation: none !important;
  }
}
</style>
