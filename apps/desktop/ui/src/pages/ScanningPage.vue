<script setup lang="ts">
// Placeholder: the scan progress screen is built on top of this page.
import PageHeader from '../components/ui/PageHeader.vue';
import { t } from '../i18n';
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-6 overflow-y-auto p-page">
    <PageHeader :title="t('scanning.title')" />
    <p class="text-body text-muted">{{ t('scanning.comingSoon') }}</p>
  </div>
</template>
