<script setup lang="ts">
import { computed, ref } from 'vue';
import type { PlanItemView } from '../../api/types.gen';
import { formatNativeCommand, formatPath } from '../../format';
import { t, tp } from '../../i18n';
import { formatEstimate } from '../../format';
import Badge from '../ui/Badge.vue';
import RiskBadge from '../RiskBadge.vue';

const props = defineProps<{
  category: string;
  items: PlanItemView[];
  homeDir: string | null;
}>();

const open = ref(true);

const total = computed(() => props.items.reduce((sum, i) => sum + i.bytes_reclaimable, 0));
const estimate = computed(() => props.items.some((i) => i.estimate));

function size(bytes: number, est: boolean): string {
  return formatEstimate(bytes, est);
}

function notUndoable(item: PlanItemView): boolean {
  return !item.undoable || item.action.kind === 'native_command';
}
</script>

<template>
  <section class="rounded-card border border-line bg-surface">
    <button
      type="button"
      class="flex w-full items-center justify-between gap-3 px-4 py-3 text-left"
      :aria-expanded="open"
      @click="open = !open"
    >
      <span class="flex items-center gap-2 text-sm font-medium text-text">
        <svg
          viewBox="0 0 24 24"
          class="size-4 text-muted transition-transform duration-200 ease-native"
          :class="open ? 'rotate-90' : ''"
          fill="none"
          stroke="currentColor"
          stroke-width="1.75"
          stroke-linecap="round"
          stroke-linejoin="round"
          aria-hidden="true"
        >
          <path d="m9 6 6 6-6 6" />
        </svg>
        {{ t(`category.${category}`) }}
        <span class="text-xs font-normal tabular-nums text-muted">
          {{ tp('plan.itemCount', items.length) }}
        </span>
      </span>
      <span class="text-sm tabular-nums text-muted">{{ size(total, estimate) }}</span>
    </button>
    <Transition name="kx-collapse">
      <ul v-if="open" class="border-t border-line">
        <li
          v-for="item in items"
          :key="item.id"
          data-testid="plan-item"
          class="flex items-start justify-between gap-4 border-b border-line px-4 py-3 last:border-b-0"
        >
          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-center gap-1.5">
              <span class="break-all font-mono text-xs text-text" :title="item.path">
                {{ formatPath(item.path, homeDir) }}
              </span>
              <RiskBadge :risk="item.risk" />
              <Badge v-if="notUndoable(item)" tone="danger">{{ t('plan.notUndoableBadge') }}</Badge>
            </div>
            <div v-if="formatNativeCommand(item.action)" class="mt-1 font-mono text-xs text-muted">
              {{ t('plan.nativeCommand', { cmd: formatNativeCommand(item.action) ?? '' }) }}
            </div>
            <div class="mt-1 text-xs text-text">{{ item.reason }}</div>
            <div v-if="item.cost" class="mt-0.5 text-xs text-muted">{{ item.cost }}</div>
          </div>
          <span class="shrink-0 text-xs tabular-nums text-text">
            {{ size(item.bytes_reclaimable, item.estimate) }}
          </span>
        </li>
      </ul>
    </Transition>
  </section>
</template>
