<script setup lang="ts">
import type { ExplainView } from '../api/types.gen';
import { formatPath } from '../format';
import { t } from '../i18n';
import { formatEstimate, formatSize } from '../format';
import RiskBadge from './RiskBadge.vue';

defineProps<{
  loading: boolean;
  error: string | null;
  explanation: ExplainView | null;
}>();

const emit = defineEmits<{
  close: [];
}>();
</script>

<template>
  <aside
    class="flex w-80 shrink-0 flex-col border-l border-line bg-surface p-4"
    :aria-label="t('explain.panelLabel')"
  >
    <div class="flex items-center justify-between border-b border-line pb-3">
      <h2 class="text-sm font-semibold text-text">
        {{ t('explain.title') }}
      </h2>
      <button
        type="button"
        class="rounded px-2 py-1 text-xs text-subtle hover:bg-surface-2 hover:text-text"
        @click="emit('close')"
      >
        {{ t('explain.close') }}
      </button>
    </div>

    <div v-if="loading" class="py-8 text-sm text-subtle">
      {{ t('explain.loading') }}
    </div>

    <div
      v-else-if="error"
      class="mt-4 rounded-md border border-danger-line bg-danger-soft p-3 text-xs text-danger"
    >
      {{ error }}
    </div>

    <div v-else-if="explanation" class="mt-4 flex flex-col gap-4 overflow-y-auto text-sm">
      <div>
        <div class="text-xs font-medium text-subtle">
          {{ t('explain.path') }}
        </div>
        <div class="mt-1 break-all font-mono text-xs text-text">
          {{ formatPath(explanation.path) }}
        </div>
      </div>

      <div v-if="explanation.rule" class="flex items-center justify-between gap-2">
        <div>
          <div class="text-xs font-medium text-subtle">
            {{ t('explain.rule') }}
          </div>
          <div class="mt-0.5 font-mono text-xs text-text">
            {{ explanation.rule }}
          </div>
        </div>
        <RiskBadge v-if="explanation.risk" :risk="explanation.risk" />
      </div>

      <div v-if="explanation.item" class="grid grid-cols-2 gap-2 rounded-md bg-surface-2 p-2.5">
        <div>
          <div class="text-xs text-subtle">{{ t('explain.reclaimable') }}</div>
          <div class="mt-0.5 font-semibold tabular-nums">
            {{ formatEstimate(explanation.item.bytes_reclaimable, explanation.item.estimate) }}
          </div>
        </div>
        <div>
          <div class="text-xs text-subtle">{{ t('explain.logical') }}</div>
          <div class="mt-0.5 font-semibold tabular-nums">
            {{ formatSize(explanation.item.bytes_logical) }}
          </div>
        </div>
      </div>

      <div v-if="explanation.item">
        <div class="text-xs font-medium text-subtle">
          {{ t('explain.reason') }}
        </div>
        <p class="mt-1 text-xs leading-relaxed text-muted">
          {{ explanation.item.reason }}
        </p>
      </div>

      <div v-if="explanation.item?.cost">
        <div class="text-xs font-medium text-subtle">
          {{ t('explain.cost') }}
        </div>
        <p class="mt-1 text-xs leading-relaxed text-muted">
          {{ explanation.item.cost }}
        </p>
      </div>

      <div v-if="explanation.item && explanation.item.held_by.length > 0">
        <div class="text-xs font-medium text-muted">
          {{ t('explain.heldBy') }}
        </div>
        <ul class="mt-1 list-disc space-y-1 pl-4 text-xs text-muted">
          <li v-for="proc in explanation.item.held_by" :key="`${proc.name}-${proc.pid}`">
            {{ proc.name }} (PID {{ proc.pid }})
          </li>
        </ul>
      </div>

      <div>
        <div class="text-xs font-medium text-subtle">
          {{ t('explain.status') }}
        </div>
        <p class="mt-1 text-xs text-muted">
          {{
            explanation.in_plan && explanation.plan_hash
              ? t('explain.inPlan', { hash: explanation.plan_hash.slice(0, 12) })
              : t('explain.notInPlan')
          }}
        </p>
      </div>

      <div v-if="explanation.reasons.length > 0">
        <div class="text-xs font-medium text-subtle">
          {{ t('explain.reasons') }}
        </div>
        <ul class="mt-1 space-y-1.5 text-xs text-muted">
          <li
            v-for="reason in explanation.reasons"
            :key="reason.code"
            class="rounded bg-surface-2 px-2 py-1.5"
          >
            {{ reason.message }}
          </li>
        </ul>
      </div>
    </div>

    <div v-else class="py-8 text-xs text-subtle">
      {{ t('explain.empty') }}
    </div>
  </aside>
</template>
