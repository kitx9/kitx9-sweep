<script setup lang="ts">
import { computed } from 'vue';
import { iconShapes, type IconName } from './icons';
import { ICON_STROKE, type IconSize } from './sizes';

const props = withDefaults(
  defineProps<{
    name: IconName;
    /** Size in CSS pixels; the stroke follows it so small icons stay crisp. */
    size?: IconSize;
    /** Names the icon for screen readers. Without it the icon is hidden from them. */
    title?: string;
    /** Turns the icon steadily, for a spinner. Under reduced motion it pulses instead. */
    spin?: boolean;
  }>(),
  { size: 16, title: undefined, spin: false },
);

const shapes = computed(() => iconShapes(props.name));
const label = computed(() =>
  props.title ? { role: 'img', 'aria-label': props.title } : { 'aria-hidden': 'true' as const },
);
</script>

<template>
  <svg
    xmlns="http://www.w3.org/2000/svg"
    viewBox="0 0 24 24"
    :width="size"
    :height="size"
    fill="none"
    stroke="currentColor"
    :stroke-width="ICON_STROKE[size]"
    stroke-linecap="round"
    stroke-linejoin="round"
    focusable="false"
    class="kx-icon"
    :class="{ 'kx-icon-spin': spin }"
    :data-icon="name"
    v-bind="label"
  >
    <title v-if="title">{{ title }}</title>
    <path
      v-for="(shape, i) in shapes"
      :key="i"
      :d="shape.d"
      :fill="shape.fill ? 'currentColor' : undefined"
      :opacity="shape.opacity"
    />
  </svg>
</template>

<style scoped>
.kx-icon {
  flex: none;
}

.kx-icon-spin {
  transform-origin: 50% 50%;
  animation: kx-icon-spin 0.8s linear infinite;
}

@keyframes kx-icon-spin {
  to {
    transform: rotate(360deg);
  }
}

/* No turning under reduced motion: a slow fade still says "working". The
   global reduced-motion rule cuts animations short, so this one opts out. */
@media (prefers-reduced-motion: reduce) {
  .kx-icon-spin {
    animation: kx-icon-pulse 1.6s ease-in-out infinite !important;
  }
}

@keyframes kx-icon-pulse {
  50% {
    opacity: 0.4;
  }
}
</style>
