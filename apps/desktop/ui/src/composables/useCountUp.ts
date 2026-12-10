// A number that counts up to its target: for sizes that grow while the user
// watches. Under `prefers-reduced-motion` it shows the target at once.
import { onBeforeUnmount, ref, watch, type Ref } from 'vue';

/** The `--kx-duration-count` motion token; script cannot ease with a CSS value. */
export const COUNT_UP_MS = 900;

function reducedMotion(): boolean {
  return window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
}

function easeOutCubic(k: number): number {
  return 1 - (1 - k) ** 3;
}

/** Follows `target`, counting up from the value on screen. It never counts down: a smaller target shows at once. */
export function useCountUp(target: () => number, durationMs = COUNT_UP_MS): Readonly<Ref<number>> {
  const shown = ref(target());
  let frame = 0;

  watch(target, (to) => {
    cancelAnimationFrame(frame);
    const from = shown.value;
    if (to <= from || reducedMotion()) {
      shown.value = to;
      return;
    }
    const start = performance.now();
    const step = (now: number) => {
      const k = Math.min(1, Math.max(0, (now - start) / durationMs));
      shown.value = from + (to - from) * easeOutCubic(k);
      if (k < 1) {
        frame = requestAnimationFrame(step);
      }
    };
    frame = requestAnimationFrame(step);
  });

  onBeforeUnmount(() => cancelAnimationFrame(frame));

  return shown;
}
