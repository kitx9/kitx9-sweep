<script setup lang="ts">
import { computed } from 'vue';
import type { DesktopPlanView, PlanStatus } from '../../api/plans';
import { formatPath, formatRelativeExpiry, formatTime, shortHash } from '../../format';
import { t, tp } from '../../i18n';
import { formatEstimate } from '../../format';
import PlanStatusChip from '../PlanStatusChip.vue';
import RiskBadge from '../RiskBadge.vue';
import Card from '../ui/Card.vue';
import type { PlanItemView } from '../../api/types.gen';

const props = defineProps<{
  plan: DesktopPlanView;
  items: PlanItemView[];
  status: PlanStatus;
  irreversibleCount: number;
}>();

// Items are already ordered (not-undoable first); keep that order per tool.
const groups = computed(() => {
  const map = new Map<string, PlanItemView[]>();
  for (const item of props.items) {
    const list = map.get(item.category) ?? [];
    list.push(item);
    map.set(item.category, list);
  }
  return [...map.entries()].map(([category, items]) => ({ category, items }));
});
</script>

<template>
  <Card>
    <dl class="grid grid-cols-2 gap-4 text-body sm:grid-cols-4">
      <div>
        <dt class="text-caption text-muted">{{ t('approve.hash') }}</dt>
        <dd class="font-mono text-text" data-testid="short-hash">{{ shortHash(plan.plan_hash) }}</dd>
      </div>
      <div>
        <dt class="text-caption text-muted">{{ t('approve.items') }}</dt>
        <dd class="tabular-nums text-text">{{ plan.totals.items }}</dd>
      </div>
      <div>
        <dt class="text-caption text-muted">{{ t('approve.total') }}</dt>
        <dd class="tabular-nums text-text">
          {{ formatEstimate(plan.totals.bytes_reclaimable, plan.totals.estimate) }}
        </dd>
      </div>
      <div>
        <dt class="text-caption text-muted">{{ t('approve.expires') }}</dt>
        <dd class="text-text" :title="formatTime(plan.expires_at)" data-testid="expires">
          {{ formatRelativeExpiry(plan.expires_at) }}
        </dd>
      </div>
    </dl>
    <div class="mt-3"><PlanStatusChip :status="status" /></div>

    <div
      v-if="irreversibleCount > 0"
      role="alert"
      data-testid="irreversible-warning"
      class="mt-4 rounded-control border border-pending bg-pending-soft px-4 py-3 text-body text-text"
    >
      <div class="font-semibold">{{ tp('approve.irreversibleTitle', irreversibleCount) }}</div>
      <p class="mt-1 text-muted">{{ t('approve.irreversibleBody') }}</p>
    </div>

    <div class="mt-4 max-h-72 overflow-y-auto rounded-control border border-line" data-testid="item-list">
      <section v-for="g in groups" :key="g.category">
        <h3
          class="sticky top-0 flex items-center justify-between bg-surface-2 px-3 py-1.5 text-caption font-medium text-muted"
        >
          <span>{{ t(`category.${g.category}`) }}</span>
          <span class="tabular-nums">{{ g.items.length }}</span>
        </h3>
        <ul class="divide-y divide-line">
          <li
            v-for="item in g.items"
            :key="item.id"
            class="flex items-center justify-between gap-3 px-3 py-1.5"
            :data-undoable="item.undoable"
          >
            <div class="min-w-0">
              <div class="truncate font-mono text-caption text-text" :title="item.path">
                {{ formatPath(item.path, plan.home_dir) }}
              </div>
              <div v-if="!item.undoable" class="text-caption font-medium text-pending">
                {{ t('approve.notUndoable') }}
              </div>
            </div>
            <div class="flex shrink-0 items-center gap-3">
              <RiskBadge :risk="item.risk" />
              <span class="w-20 text-right text-caption tabular-nums text-muted">
                {{ formatEstimate(item.bytes_reclaimable, item.estimate) }}
              </span>
            </div>
          </li>
        </ul>
      </section>
    </div>
  </Card>
</template>
