<script setup lang="ts">
import { House } from 'lucide-vue-next';
import { useRouter } from 'vue-router';
import Button from '../components/ui/Button.vue';
import EmptyState from '../components/ui/EmptyState.vue';
import PageHeader from '../components/ui/PageHeader.vue';
import { t } from '../i18n';

const router = useRouter();
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-6 overflow-y-auto p-page">
    <PageHeader :title="t('home.title')" />
    <EmptyState
      :icon="House"
      :title="t('home.placeholderTitle')"
      :body="t('home.placeholderBody')"
    >
      <template #action>
        <Button variant="primary" @click="router.push({ name: 'scan' })">
          {{ t('home.goToScan') }}
        </Button>
      </template>
    </EmptyState>
  </div>
</template>
