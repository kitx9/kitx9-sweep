<script setup lang="ts">
import { computed } from 'vue';
import type { BadgeTone } from './types';

const props = withDefaults(defineProps<{ tone?: BadgeTone }>(), { tone: 'neutral' });

const TONES: Record<BadgeTone, string> = {
  neutral: 'bg-surface-3 text-muted',
  accent: 'bg-accent-soft text-accent-strong',
  pending: 'bg-pending-soft text-pending',
  danger: 'bg-danger-soft text-danger',
  ok: 'bg-ok-soft text-ok',
  'risk-regenerable': 'bg-risk-regenerable-soft text-risk-regenerable',
  'risk-redownload': 'bg-risk-redownload-soft text-risk-redownload',
  'risk-user-data': 'bg-risk-user-data-soft text-risk-user-data',
  'risk-protected': 'bg-risk-protected-soft text-risk-protected',
};

const toneClass = computed(() => TONES[props.tone]);
</script>

<template>
  <span
    :data-tone="tone"
    class="inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-caption font-medium whitespace-nowrap"
    :class="toneClass"
  >
    <slot />
  </span>
</template>
