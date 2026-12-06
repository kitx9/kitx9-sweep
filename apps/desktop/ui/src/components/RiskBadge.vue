<script setup lang="ts">
import { computed } from 'vue';
import type { Risk } from '../api/types.gen';
import { t } from '../i18n';

const props = defineProps<{
  risk: Risk;
}>();

const badgeClass = computed(() => {
  switch (props.risk) {
    case 'regenerable':
      return 'bg-emerald-100 text-emerald-800 dark:bg-emerald-950/70 dark:text-emerald-300';
    case 'redownload':
      return 'bg-amber-100 text-amber-800 dark:bg-amber-950/70 dark:text-amber-300';
    case 'user-data':
      return 'bg-rose-100 text-rose-800 dark:bg-rose-950/70 dark:text-rose-300';
    case 'protected':
      return 'bg-slate-200 text-slate-700 dark:bg-slate-800 dark:text-slate-300';
  }
});
</script>

<template>
  <span
    class="inline-flex items-center rounded-full px-2 py-0.5 text-xs font-medium"
    :class="badgeClass"
  >
    {{ t(`risk.${risk}`) }}
  </span>
</template>
