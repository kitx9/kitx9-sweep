<script setup lang="ts">
import type { Risk } from '../../api/types.gen';
import { t } from '../../i18n';

const search = defineModel<string>('search', { required: true });
const risk = defineModel<Risk | 'all'>('risk', { required: true });
</script>

<template>
  <div class="flex flex-wrap items-center gap-2">
    <input
      v-model="search"
      type="search"
      :placeholder="t('scan.searchPlaceholder')"
      :aria-label="t('scan.searchPlaceholder')"
      class="h-8 w-64 rounded-control border border-line bg-surface px-3 text-body text-text placeholder:text-muted focus:border-accent focus:outline-none"
    />
    <select
      v-model="risk"
      :aria-label="t('scan.filterByRisk')"
      class="h-8 rounded-control border border-line bg-surface px-2.5 text-body text-text"
    >
      <option value="all">{{ t('scan.allRisks') }}</option>
      <option value="regenerable">{{ t('risk.regenerable') }}</option>
      <option value="redownload">{{ t('risk.redownload') }}</option>
      <option value="user_data">{{ t('risk.user_data') }}</option>
    </select>
  </div>
</template>
