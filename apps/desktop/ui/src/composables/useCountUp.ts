// A number that counts up to its target: for sizes that grow while the user
// watches. Under `prefers-reduced-motion` it shows the target at once.
import { onBeforeUnmount, ref, watch, type Ref } from 'vue';

/** The `--kx-duration-count` motion token; script cannot ease with a CSS value. */
export const COUNT_UP_MS = 900;

export function reducedMotion(): boolean {
  return window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
}

function easeOutCubic(k: number): number {
  return 1 - (1 - k) ** 3;
}

/**
 * Follows `target`, counting from the value on screen. A smaller target shows
 * at once, unless `countDown` asks to count towards it too.
 */
export function useCountUp(
  target: () => number,
  durationMs = COUNT_UP_MS,
  { countDown = false }: { countDown?: boolean } = {},
): Readonly<Ref<number>> {
  const shown = ref(target());
  let frame = 0;

  watch(target, (to) => {
    cancelAnimationFrame(frame);
    const from = shown.value;
    if (to === from || (to < from && !countDown) || reducedMotion()) {
      shown.value = to;
      return;
    }
    let start = performance.now();
    const step = (now: number) => {
      // A frame's clock may run behind `performance.now()`; then time from the first frame.
      start = Math.min(start, now);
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
