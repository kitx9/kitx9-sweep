<script setup lang="ts">
import { computed } from 'vue';
import type { DesktopPlanView } from '../../api/plans';
import { formatTime, shortHash, sortPlanItems } from '../../format';
import { t, tp } from '../../i18n';
import { formatEstimate, formatSize } from '../../format';
import PlanStatusChip from '../PlanStatusChip.vue';
import Button from '../ui/Button.vue';
import PageHeader from '../ui/PageHeader.vue';
import StatTile from '../ui/StatTile.vue';
import PlanItemGroup from './PlanItemGroup.vue';

const props = defineProps<{ plan: DesktopPlanView }>();
const emit = defineEmits<{ approve: []; viewRuns: [] }>();

const groups = computed(() => {
  const map = new Map<string, ReturnType<typeof sortPlanItems>>();
  for (const item of sortPlanItems(props.plan.items)) {
    const list = map.get(item.category);
    if (list) list.push(item);
    else map.set(item.category, [item]);
  }
  // Groups holding a non-undoable item come first, then by reclaimable size.
  const weight = (items: ReturnType<typeof sortPlanItems>) =>
    items.reduce((s, i) => s + i.bytes_reclaimable, 0);
  const risky = (items: ReturnType<typeof sortPlanItems>) =>
    items.some((i) => !i.undoable || i.action.kind === 'native_command');
  return Array.from(map.entries())
    .map(([category, items]) => ({ category, items }))
    .sort(
      (a, b) =>
        Number(risky(b.items)) - Number(risky(a.items)) || weight(b.items) - weight(a.items),
    );
});

const notUndoableCount = computed(
  () => props.plan.items.filter((i) => !i.undoable || i.action.kind === 'native_command').length,
);
const reclaimable = computed(
  () => formatEstimate(props.plan.totals.bytes_reclaimable, props.plan.totals.estimate),
);
const expired = computed(() => props.plan.status === 'expired');
</script>

<template>
  <div class="flex flex-col gap-5" :class="expired ? 'opacity-70' : ''">
    <PageHeader :title="shortHash(plan.plan_hash)">
      <template #actions>
        <PlanStatusChip :status="plan.status" />
        <Button v-if="plan.status === 'pending'" variant="primary" @click="emit('approve')">
          {{ t('plan.reviewAndApprove') }}
        </Button>
        <Button v-else-if="plan.status === 'applied'" variant="secondary" @click="emit('viewRuns')">
          {{ t('plan.viewRun') }}
        </Button>
      </template>
    </PageHeader>
    <div class="-mt-3 break-all font-mono text-xs text-muted" :title="plan.plan_hash">
      {{ t('plan.planHash') }}: {{ plan.plan_hash }}
    </div>
    <div class="-mt-3 flex flex-wrap gap-x-4 text-xs tabular-nums text-muted">
      <span>{{ t('plan.created') }}: {{ formatTime(plan.created_at) }}</span>
      <span>{{ t('plan.expires') }}: {{ formatTime(plan.expires_at) }}</span>
    </div>

    <p
      v-if="expired"
      role="status"
      class="rounded-control border border-line bg-surface-2 px-4 py-3 text-sm text-text"
    >
      {{ t('plan.expiredNotice') }}
    </p>

    <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
      <StatTile :label="t('plan.totals.items')" :value="String(plan.totals.items)" />
      <StatTile :label="t('plan.totals.reclaimable')" :value="reclaimable" />
      <StatTile :label="t('plan.totals.logical')" :value="formatSize(plan.totals.bytes_logical)" />
    </div>

    <div
      v-if="notUndoableCount > 0"
      class="rounded-control border border-pending-line bg-pending-soft px-4 py-3 text-xs text-text"
    >
      {{ tp('plan.notUndoableNotice', notUndoableCount) }}
    </div>

    <div class="flex flex-col gap-3">
      <PlanItemGroup
        v-for="g in groups"
        :key="g.category"
        :category="g.category"
        :items="g.items"
        :home-dir="plan.home_dir ?? null"
      />
    </div>

    <p v-if="plan.totals.estimate" class="text-xs text-muted">{{ t('plan.estimateNote') }}</p>
  </div>
</template>
