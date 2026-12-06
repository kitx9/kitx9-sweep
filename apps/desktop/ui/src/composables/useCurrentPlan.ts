import { ref } from 'vue';

const currentPlanHash = ref<string | null>(null);

export function useCurrentPlan() {
  function setCurrentPlanHash(hash: string | null) {
    currentPlanHash.value = hash;
  }

  return {
    currentPlanHash,
    setCurrentPlanHash,
  };
}
