<script setup lang="ts">
import type { RunSummary } from '../../api/runs';
import { formatBytes, t } from '../../i18n';
import Button from '../ui/Button.vue';

defineProps<{ run: RunSummary; submitting: boolean }>();
const emit = defineEmits<{ cancel: []; confirm: [] }>();
</script>

<template>
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-text/40 p-4" role="dialog" aria-modal="true" :aria-label="t('runs.undo.dialogTitle')">
    <div class="w-full max-w-md rounded-card border border-line bg-surface p-5 shadow-lg">
      <h2 class="text-base font-semibold text-text">{{ t('runs.undo.dialogTitle') }}</h2>
      <p class="mt-2 text-sm text-text">
        {{
          t('runs.undo.dialogBody', {
            runId: run.id,
            plan: run.plan_hash.slice(0, 12),
            pending: formatBytes(run.pending_trash),
          })
        }}
      </p>
      <p class="mt-3 rounded-control bg-pending-soft px-3 py-2 text-xs text-pending">
        {{ t('runs.undo.dialogWarning') }}
      </p>
      <div class="mt-5 flex justify-end gap-2">
        <Button variant="secondary" :disabled="submitting" @click="emit('cancel')">{{ t('runs.undo.cancel') }}</Button>
        <Button variant="primary" :loading="submitting" @click="emit('confirm')">
          {{ submitting ? t('runs.undo.confirming') : t('runs.undo.confirm') }}
        </Button>
      </div>
    </div>
  </div>
</template>
