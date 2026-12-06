<script setup lang="ts">
import { t } from '../i18n';
</script>

<template>
  <div class="p-6">
    <h1 class="text-xl font-semibold text-slate-900 dark:text-slate-100">
      {{ t('placeholder.approveTitle') }}
    </h1>
    <p class="mt-2 text-sm text-slate-600 dark:text-slate-400">
      {{ t('placeholder.approveBody') }}
    </p>
  </div>
</template>
