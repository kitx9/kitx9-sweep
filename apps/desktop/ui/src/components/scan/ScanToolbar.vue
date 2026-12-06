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
      class="kx-field w-64"
    />
    <select
      v-model="risk"
      :aria-label="t('scan.filterByRisk')"
      class="kx-select"
    >
      <option value="all">{{ t('scan.allRisks') }}</option>
      <option value="regenerable">{{ t('risk.regenerable') }}</option>
      <option value="redownload">{{ t('risk.redownload') }}</option>
      <option value="user_data">{{ t('risk.user_data') }}</option>
    </select>
  </div>
</template>
