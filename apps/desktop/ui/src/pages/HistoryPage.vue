<script setup lang="ts">
// Placeholder: the list of past cleanups, with Undo, is built on top of this page.
import PageHeader from '../components/ui/PageHeader.vue';
import { t } from '../i18n';
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-6 overflow-y-auto p-page">
    <PageHeader :title="t('app.nav.history')" />
    <p class="text-body text-muted">{{ t('history.comingSoon') }}</p>
  </div>
</template>
