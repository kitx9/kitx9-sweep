<script setup lang="ts">
import AutoApproveSection from '../components/settings/AutoApproveSection.vue';
import PageHeader from '../components/ui/PageHeader.vue';
import { t } from '../i18n';
</script>

<template>
  <div class="h-full min-h-0 overflow-y-auto p-page" data-page="settings">
    <div class="mx-auto flex max-w-[720px] flex-col gap-6">
      <PageHeader :title="t('settings.title')" :subtitle="t('settings.subtitle')" />
      <AutoApproveSection />
    </div>
  </div>
</template>
