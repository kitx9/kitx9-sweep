import { computed, ref } from 'vue';

/**
 * Whether kitx9-sweep can read the disk, as the doctor reports it. `unknown`
 * means nothing has checked yet; the UI never guesses `ok`.
 */
export type PermissionHealth = 'ok' | 'missing' | 'unknown';

const permission = ref<PermissionHealth>('unknown');

/**
 * Stub until the backend exposes a doctor command: it always reports
 * `unknown`. The doctor task replaces the body of `refresh` with the real call.
 */
export function useHealth() {
  async function refresh(): Promise<void> {
    permission.value = 'unknown';
  }

  return {
    permission: computed(() => permission.value),
    refresh,
  };
}
