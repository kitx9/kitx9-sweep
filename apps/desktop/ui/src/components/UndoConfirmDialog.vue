<script setup lang="ts">
import type { RunSummary } from '../api/runs';
import { formatBytes, t } from '../i18n';

defineProps<{
  run: RunSummary;
  submitting: boolean;
}>();

const emit = defineEmits<{
  cancel: [];
  confirm: [];
}>();
</script>

<template>
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/50 p-4"
    role="dialog"
    aria-modal="true"
    :aria-label="t('runs.undo.dialogTitle')"
  >
    <div
      class="w-full max-w-md rounded-lg border border-slate-200 bg-white p-5 shadow-xl dark:border-slate-800 dark:bg-slate-900"
    >
      <h2 class="text-base font-semibold text-slate-900 dark:text-slate-100">
        {{ t('runs.undo.dialogTitle') }}
      </h2>
      <p class="mt-2 text-sm text-slate-700 dark:text-slate-300">
        {{
          t('runs.undo.dialogBody', {
            runId: run.id,
            plan: run.plan_hash.slice(0, 12),
            pending: formatBytes(run.pending_trash),
          })
        }}
      </p>
      <p
        class="mt-3 rounded-md border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:border-amber-900/60 dark:bg-amber-950/40 dark:text-amber-200"
      >
        {{ t('runs.undo.dialogWarning') }}
      </p>

      <div class="mt-5 flex justify-end gap-2">
        <button
          type="button"
          class="rounded-md border border-slate-300 bg-white px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:bg-slate-800"
          :disabled="submitting"
          @click="emit('cancel')"
        >
          {{ t('runs.undo.cancel') }}
        </button>
        <button
          type="button"
          class="rounded-md bg-blue-600 px-3.5 py-1.5 text-sm font-medium text-white hover:bg-blue-700 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-blue-500 dark:hover:bg-blue-400"
          :disabled="submitting"
          @click="emit('confirm')"
        >
          {{ submitting ? t('runs.undo.confirming') : t('runs.undo.confirm') }}
        </button>
      </div>
    </div>
  </div>
</template>
