<template>
  <!-- The success mark: the disc settles in, the ring and then the check draw. -->
  <svg
    class="kx-fda-ok"
    viewBox="0 0 64 64"
    width="64"
    height="64"
    fill="none"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
    focusable="false"
    data-part="fda-granted-mark"
  >
    <circle class="disc" cx="32" cy="32" r="29" />
    <circle class="ring" cx="32" cy="32" r="29" pathLength="1" transform="rotate(-90 32 32)" />
    <path class="tick" d="M20 33l8.5 8.5L45 24" pathLength="1" />
  </svg>
</template>

<style scoped>
.kx-fda-ok {
  animation: kx-fda-pop var(--kx-duration-bounce) var(--kx-spring-bounce) backwards;
}
.disc {
  fill: var(--kx-ok-soft);
}
.ring {
  stroke: var(--kx-ok-solid);
  stroke-width: 3;
  stroke-dasharray: 1 1;
  animation: kx-fda-stroke var(--kx-duration-draw) var(--kx-ease-out) backwards;
}
.tick {
  stroke: var(--kx-ok-solid);
  stroke-width: 5;
  stroke-dasharray: 1 1;
  animation: kx-fda-stroke 400ms var(--kx-ease-out) 300ms backwards;
}

@keyframes kx-fda-pop {
  from {
    opacity: 0;
    transform: scale(0.6);
  }
}
@keyframes kx-fda-stroke {
  from {
    opacity: 0;
    stroke-dashoffset: 1;
  }
  5% {
    opacity: 1;
  }
}

/* Already drawn; the sheet content fades in. */
@media (prefers-reduced-motion: reduce) {
  .kx-fda-ok,
  .ring,
  .tick {
    animation: none !important;
  }
}
</style>
