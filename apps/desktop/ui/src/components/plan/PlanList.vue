<script setup lang="ts">
import type { DesktopPlanView } from '../../api/plans';
import { formatRelativeExpiry, formatTime, shortHash } from '../../format';
import { formatBytes, t } from '../../i18n';
import PlanStatusChip from '../PlanStatusChip.vue';

defineProps<{
  plans: DesktopPlanView[];
  selectedHash: string | null;
  error: string | null;
}>();

const emit = defineEmits<{ select: [hash: string] }>();

function itemCount(count: number): string {
  return count === 1 ? t('plan.itemCountOne') : t('plan.itemCount', { count });
}

function relativeCreated(createdAt: number): string {
  const diff = Date.now() - createdAt;
  const minutes = Math.floor(diff / 60_000);
  if (minutes < 1) return t('plan.relative.createdJustNow');
  if (minutes < 60) return t('plan.relative.createdMinutesAgo', { n: minutes });
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return t('plan.relative.createdHoursAgo', { n: hours });
  return t('plan.relative.createdDaysAgo', { n: Math.floor(hours / 24) });
}
</script>

<template>
  <aside class="flex w-72 shrink-0 flex-col border-r border-line bg-surface">
    <div class="border-b border-line px-4 py-3 text-xs font-medium text-muted">
      {{ t('plan.savedPlans') }}
    </div>
    <div
      v-if="error"
      role="alert"
      class="m-3 rounded-control border border-danger-line bg-danger-soft px-3 py-2 text-xs text-danger"
    >
      {{ error }}
    </div>
    <ul class="min-h-0 flex-1 overflow-y-auto">
      <li v-for="plan in plans" :key="plan.plan_hash" class="border-b border-line">
        <button
          type="button"
          :aria-pressed="selectedHash === plan.plan_hash"
          class="flex w-full flex-col gap-1.5 px-4 py-3 text-left hover:bg-surface-2"
          :class="[
            selectedHash === plan.plan_hash ? 'bg-accent-soft' : '',
            plan.status === 'expired' ? 'opacity-60' : '',
          ]"
          @click="emit('select', plan.plan_hash)"
        >
          <div class="flex items-center justify-between gap-2">
            <span class="font-mono text-xs font-medium text-text">{{ shortHash(plan.plan_hash) }}</span>
            <PlanStatusChip :status="plan.status" />
          </div>
          <div class="flex items-center justify-between gap-2 text-xs tabular-nums text-text">
            <span>{{ itemCount(plan.totals.items) }}</span>
            <span>
              {{ plan.totals.estimate ? '~' : '' }}{{ formatBytes(plan.totals.bytes_reclaimable) }}
            </span>
          </div>
          <div class="flex flex-col gap-0.5 text-xs tabular-nums text-muted">
            <span :title="formatTime(plan.created_at)">
              {{ t('plan.created') }}: {{ relativeCreated(plan.created_at) }}
            </span>
            <span :title="formatTime(plan.expires_at)">
              {{ t('plan.expires') }}: {{ formatRelativeExpiry(plan.expires_at) }}
            </span>
          </div>
        </button>
      </li>
    </ul>
  </aside>
</template>
