<script setup lang="ts">
// Placeholder: the screen after a cleanup, with Undo, is built on top of this page.
import PageHeader from '../components/ui/PageHeader.vue';
import { t } from '../i18n';
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-6 overflow-y-auto p-page">
    <PageHeader :title="t('cleaned.title')" />
    <p class="text-body text-muted">{{ t('cleaned.comingSoon') }}</p>
  </div>
</template>
