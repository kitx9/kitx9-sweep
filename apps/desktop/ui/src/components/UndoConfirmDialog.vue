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
    class="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-4"
    role="dialog"
    aria-modal="true"
    :aria-label="t('runs.undo.dialogTitle')"
  >
    <div
      class="w-full max-w-md rounded-lg border border-line bg-surface p-5 shadow-xl"
    >
      <h2 class="text-base font-semibold text-text">
        {{ t('runs.undo.dialogTitle') }}
      </h2>
      <p class="mt-2 text-sm text-muted">
        {{
          t('runs.undo.dialogBody', {
            runId: run.id,
            plan: run.plan_hash.slice(0, 12),
            pending: formatBytes(run.pending_trash),
          })
        }}
      </p>
      <p
        class="mt-3 rounded-md border border-line bg-surface-2 px-3 py-2 text-xs text-muted"
      >
        {{ t('runs.undo.dialogWarning') }}
      </p>

      <div class="mt-5 flex justify-end gap-2">
        <button
          type="button"
          class="rounded-md border border-line-strong bg-surface px-3 py-1.5 text-sm font-medium text-muted hover:bg-surface-2 disabled:opacity-50"
          :disabled="submitting"
          @click="emit('cancel')"
        >
          {{ t('runs.undo.cancel') }}
        </button>
        <button
          type="button"
          class="rounded-md bg-accent px-3.5 py-1.5 text-sm font-medium text-accent-fg hover:bg-accent-hover disabled:cursor-not-allowed disabled:opacity-50"
          :disabled="submitting"
          @click="emit('confirm')"
        >
          {{ submitting ? t('runs.undo.confirming') : t('runs.undo.confirm') }}
        </button>
      </div>
    </div>
  </div>
</template>
