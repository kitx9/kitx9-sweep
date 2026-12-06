<script setup lang="ts">
import type { PlanStatus } from '../api/plans';
import { t } from '../i18n';
import Badge from './ui/Badge.vue';
import type { BadgeTone } from './ui/types';

defineProps<{
  status: PlanStatus;
}>();

// Amber only for "waiting for approval"; green once applied.
const TONE: Record<PlanStatus, BadgeTone> = {
  pending: 'pending',
  approved: 'accent',
  expired: 'neutral',
  applied: 'ok',
};
</script>

<template>
  <Badge :tone="TONE[status]">{{ t(`plan.status.${status}`) }}</Badge>
</template>
