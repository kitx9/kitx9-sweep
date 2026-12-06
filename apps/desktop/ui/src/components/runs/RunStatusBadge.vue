<script setup lang="ts">
import { computed } from 'vue';
import type { RunSummary } from '../../api/runs';
import { t } from '../../i18n';
import Badge from '../ui/Badge.vue';

const props = defineProps<{ status: RunSummary['status'] }>();

const tone = computed(() => {
  switch (props.status) {
    case 'completed':
      return 'ok';
    case 'failed':
      return 'danger';
    case 'partial':
      return 'pending';
    default:
      return 'neutral';
  }
});
</script>

<template>
  <Badge :tone="tone">{{ t(`runs.status.${status}`) }}</Badge>
</template>
