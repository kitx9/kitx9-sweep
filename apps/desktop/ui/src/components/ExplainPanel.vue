<script setup lang="ts">
import type { ExplainView } from '../api/types.gen';
import { formatPath } from '../format';
import { formatBytes, t } from '../i18n';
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
    class="flex w-80 shrink-0 flex-col border-l border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900"
    :aria-label="t('explain.panelLabel')"
  >
    <div class="flex items-center justify-between border-b border-slate-200 pb-3 dark:border-slate-800">
      <h2 class="text-sm font-semibold text-slate-900 dark:text-slate-100">
        {{ t('explain.title') }}
      </h2>
      <button
        type="button"
        class="rounded px-2 py-1 text-xs text-slate-500 hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
        @click="emit('close')"
      >
        {{ t('explain.close') }}
      </button>
    </div>

    <div v-if="loading" class="py-8 text-sm text-slate-500 dark:text-slate-400">
      {{ t('explain.loading') }}
    </div>

    <div
      v-else-if="error"
      class="mt-4 rounded-md border border-rose-200 bg-rose-50 p-3 text-xs text-rose-800 dark:border-rose-900 dark:bg-rose-950/50 dark:text-rose-200"
    >
      {{ error }}
    </div>

    <div v-else-if="explanation" class="mt-4 flex flex-col gap-4 overflow-y-auto text-sm">
      <div>
        <div class="text-xs font-medium text-slate-500 dark:text-slate-400">
          {{ t('explain.path') }}
        </div>
        <div class="mt-1 break-all font-mono text-xs text-slate-900 dark:text-slate-100">
          {{ formatPath(explanation.path) }}
        </div>
      </div>

      <div v-if="explanation.rule" class="flex items-center justify-between gap-2">
        <div>
          <div class="text-xs font-medium text-slate-500 dark:text-slate-400">
            {{ t('explain.rule') }}
          </div>
          <div class="mt-0.5 font-mono text-xs text-slate-800 dark:text-slate-200">
            {{ explanation.rule }}
          </div>
        </div>
        <RiskBadge v-if="explanation.risk" :risk="explanation.risk" />
      </div>

      <div v-if="explanation.item" class="grid grid-cols-2 gap-2 rounded-md bg-slate-50 p-2.5 dark:bg-slate-800/60">
        <div>
          <div class="text-xs text-slate-500 dark:text-slate-400">{{ t('explain.reclaimable') }}</div>
          <div class="mt-0.5 font-semibold tabular-nums">
            {{ explanation.item.estimate ? '~' : '' }}{{ formatBytes(explanation.item.bytes_reclaimable) }}
          </div>
        </div>
        <div>
          <div class="text-xs text-slate-500 dark:text-slate-400">{{ t('explain.logical') }}</div>
          <div class="mt-0.5 font-semibold tabular-nums">
            {{ formatBytes(explanation.item.bytes_logical) }}
          </div>
        </div>
      </div>

      <div v-if="explanation.item">
        <div class="text-xs font-medium text-slate-500 dark:text-slate-400">
          {{ t('explain.reason') }}
        </div>
        <p class="mt-1 text-xs leading-relaxed text-slate-700 dark:text-slate-300">
          {{ explanation.item.reason }}
        </p>
      </div>

      <div v-if="explanation.item?.cost">
        <div class="text-xs font-medium text-slate-500 dark:text-slate-400">
          {{ t('explain.cost') }}
        </div>
        <p class="mt-1 text-xs leading-relaxed text-slate-700 dark:text-slate-300">
          {{ explanation.item.cost }}
        </p>
      </div>

      <div v-if="explanation.item && explanation.item.held_by.length > 0">
        <div class="text-xs font-medium text-amber-700 dark:text-amber-300">
          {{ t('explain.heldBy') }}
        </div>
        <ul class="mt-1 list-disc space-y-1 pl-4 text-xs text-slate-700 dark:text-slate-300">
          <li v-for="proc in explanation.item.held_by" :key="`${proc.name}-${proc.pid}`">
            {{ proc.name }} (PID {{ proc.pid }})
          </li>
        </ul>
      </div>

      <div>
        <div class="text-xs font-medium text-slate-500 dark:text-slate-400">
          {{ t('explain.status') }}
        </div>
        <p class="mt-1 text-xs text-slate-700 dark:text-slate-300">
          {{
            explanation.in_plan && explanation.plan_hash
              ? t('explain.inPlan', { hash: explanation.plan_hash.slice(0, 12) })
              : t('explain.notInPlan')
          }}
        </p>
      </div>

      <div v-if="explanation.reasons.length > 0">
        <div class="text-xs font-medium text-slate-500 dark:text-slate-400">
          {{ t('explain.reasons') }}
        </div>
        <ul class="mt-1 space-y-1.5 text-xs text-slate-700 dark:text-slate-300">
          <li
            v-for="reason in explanation.reasons"
            :key="reason.code"
            class="rounded bg-slate-100 px-2 py-1.5 dark:bg-slate-800"
          >
            {{ reason.message }}
          </li>
        </ul>
      </div>
    </div>

    <div v-else class="py-8 text-xs text-slate-500 dark:text-slate-400">
      {{ t('explain.empty') }}
    </div>
  </aside>
</template>
