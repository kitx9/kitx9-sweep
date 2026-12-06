<script setup lang="ts">
import { computed } from 'vue';
import { useRoute } from 'vue-router';
import { t } from '../i18n';

const route = useRoute();
const planHash = computed(() => {
  const hash = route.query.hash;
  return typeof hash === 'string' && hash.length > 0 ? hash : null;
});
</script>

<template>
  <div class="p-6">
    <h1 class="text-xl font-semibold text-slate-900 dark:text-slate-100">
      {{ t('placeholder.planTitle') }}
    </h1>
    <p class="mt-2 text-sm text-slate-600 dark:text-slate-400">
      {{ t('placeholder.planBody') }}
    </p>
    <div
      v-if="planHash"
      class="mt-4 rounded-lg border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900"
    >
      <div class="text-xs font-medium text-slate-500 dark:text-slate-400">
        {{ t('placeholder.planHashLabel') }}
      </div>
      <div class="mt-1 break-all font-mono text-xs text-slate-900 dark:text-slate-100">
        {{ planHash }}
      </div>
    </div>
  </div>
</template>
