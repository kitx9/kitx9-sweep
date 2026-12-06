import { computed, ref } from 'vue';
import { listPlans } from '../api/plans';

/**
 * How many saved plans wait for a human approval, from `list_plans`. `null`
 * while unknown (not loaded yet, or the call failed): the sidebar then shows
 * no badge rather than a number the engine did not give.
 */
const count = ref<number | null>(null);
let inFlight: Promise<void> | null = null;

async function load(): Promise<void> {
  try {
    const plans = await listPlans();
    count.value = plans.filter((plan) => plan.status === 'pending').length;
  } catch {
    count.value = null;
  }
}

export function usePendingApprovals() {
  function refresh(): Promise<void> {
    inFlight ??= load().finally(() => {
      inFlight = null;
    });
    return inFlight;
  }

  return {
    count: computed(() => count.value),
    refresh,
  };
}
