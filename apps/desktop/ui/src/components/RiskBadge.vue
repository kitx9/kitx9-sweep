<script setup lang="ts">
import type { Risk } from '../api/types.gen';
import { t } from '../i18n';
import Badge from './ui/Badge.vue';
import type { BadgeTone } from './ui/types';

defineProps<{
  risk: Risk;
}>();

const TONE: Record<Risk, BadgeTone> = {
  regenerable: 'risk-regenerable',
  redownload: 'risk-redownload',
  user_data: 'risk-user-data',
  protected: 'risk-protected',
};
</script>

<template>
  <Badge :tone="TONE[risk]">{{ t(`risk.${risk}`) }}</Badge>
</template>
