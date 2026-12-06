<script setup lang="ts">
import { Stethoscope } from 'lucide-vue-next';
import EmptyState from '../components/ui/EmptyState.vue';
import PageHeader from '../components/ui/PageHeader.vue';
import { t } from '../i18n';
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-6 overflow-y-auto p-page">
    <PageHeader :title="t('doctor.title')" />
    <EmptyState
      :icon="Stethoscope"
      :title="t('doctor.placeholderTitle')"
      :body="t('doctor.placeholderBody')"
    />
  </div>
</template>
