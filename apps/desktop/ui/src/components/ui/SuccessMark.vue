<script setup lang="ts">
// The app's one success mark (Cleaned, Full Disk Access granted). It draws
// itself: the circle, then the tick, then a small settle. Under reduced motion
// it is simply there.
withDefaults(defineProps<{ size?: number }>(), { size: 64 });
</script>

<template>
  <svg
    class="kx-success text-ok-solid"
    :width="size"
    :height="size"
    viewBox="0 0 64 64"
    fill="none"
    stroke="currentColor"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
    focusable="false"
    data-part="success-mark"
  >
    <circle class="kx-success-ring" cx="32" cy="32" r="30" stroke-width="3" />
    <path class="kx-success-tick" d="M20 33l8 8 16-17" stroke-width="3.4" />
  </svg>
</template>

<style scoped>
.kx-success {
  flex: none;
  animation: kx-success-settle var(--kx-duration-bounce) var(--kx-spring-bounce) 500ms both;
}

/* Each dash is longer than its shape, so an offset of one dash hides it all. */
.kx-success-ring {
  transform: rotate(-90deg);
  transform-origin: center;
  stroke-dasharray: 189;
  animation: kx-success-ring 500ms var(--kx-ease-out) both;
}

.kx-success-tick {
  stroke-dasharray: 40;
  animation: kx-success-tick 450ms var(--kx-ease-out) 320ms both;
}

@keyframes kx-success-ring {
  from {
    stroke-dashoffset: 189;
  }
}

@keyframes kx-success-tick {
  from {
    stroke-dashoffset: 40;
  }
}

@keyframes kx-success-settle {
  from {
    transform: scale(0.94);
  }
}

@media (prefers-reduced-motion: reduce) {
  .kx-success,
  .kx-success-ring,
  .kx-success-tick {
    animation: none !important;
  }
}
</style>
