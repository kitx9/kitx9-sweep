<script setup lang="ts">
import { computed } from 'vue';
import type { PlanStatus } from '../api/plans';
import { t } from '../i18n';

const props = defineProps<{
  status: PlanStatus;
}>();

const chipClass = computed(() => {
  switch (props.status) {
    case 'pending':
      return 'bg-amber-100 text-amber-800 dark:bg-amber-950/70 dark:text-amber-300';
    case 'approved':
      return 'bg-blue-100 text-blue-800 dark:bg-blue-950/70 dark:text-blue-300';
    case 'expired':
      return 'bg-slate-200 text-slate-700 dark:bg-slate-800 dark:text-slate-300';
    case 'applied':
      return 'bg-emerald-100 text-emerald-800 dark:bg-emerald-950/70 dark:text-emerald-300';
  }
});
</script>

<template>
  <span
    class="inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-xs font-medium"
    :class="chipClass"
  >
    {{ t(`plan.status.${status}`) }}
  </span>
</template>
