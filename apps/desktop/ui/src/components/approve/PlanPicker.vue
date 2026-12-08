<script setup lang="ts">
import { ChevronRight } from 'lucide-vue-next';
import type { DesktopPlanView } from '../../api/plans';
import { formatRelativeExpiry, shortHash } from '../../format';
import { t, tp } from '../../i18n';
import { formatEstimate } from '../../format';

defineProps<{ plans: DesktopPlanView[] }>();
const emit = defineEmits<{ pick: [plan: DesktopPlanView] }>();
</script>

<template>
  <ul class="flex flex-col gap-3" data-testid="plan-picker">
    <li v-for="p in plans" :key="p.plan_hash">
      <button
        type="button"
        data-testid="picker-card"
        class="flex w-full items-center justify-between gap-4 rounded-card border border-line bg-surface px-5 py-4 text-left hover:bg-surface-2 focus:outline-none focus:ring-2 focus:ring-accent-soft"
        @click="emit('pick', p)"
      >
        <span class="flex flex-col gap-1">
          <span class="font-mono text-body text-text">{{ shortHash(p.plan_hash) }}</span>
          <span class="text-caption text-muted tabular-nums">
            {{ tp('approve.itemCount', p.totals.items) }} ·
            {{ formatEstimate(p.totals.bytes_reclaimable, p.totals.estimate) }}
          </span>
        </span>
        <span class="flex items-center gap-2 text-caption text-muted">
          <span class="rounded-full bg-pending-soft px-2 py-0.5 text-pending">
            {{ t('approve.expiresAt', { when: formatRelativeExpiry(p.expires_at) }) }}
          </span>
          <ChevronRight :size="16" aria-hidden="true" />
        </span>
      </button>
    </li>
  </ul>
</template>
