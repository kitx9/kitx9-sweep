<script setup lang="ts">
import type { RunSummary } from '../../api/runs';
import { t } from '../../i18n';
import { formatSize } from '../../format';
import Button from '../ui/Button.vue';
import Sheet from '../ui/Sheet.vue';

defineProps<{ run: RunSummary; submitting: boolean }>();
const emit = defineEmits<{ cancel: []; confirm: [] }>();
</script>

<template>
  <Sheet :title="t('runs.undo.dialogTitle')" :dismissible="!submitting" @close="emit('cancel')">
    <p>
      {{
        t('runs.undo.dialogBody', {
          runId: run.id,
          plan: run.plan_hash.slice(0, 12),
          pending: formatSize(run.pending_trash),
        })
      }}
    </p>
    <p class="mt-3 rounded-control bg-pending-soft px-3 py-2 text-caption text-pending">
      {{ t('runs.undo.dialogWarning') }}
    </p>
    <template #actions>
      <Button variant="secondary" :disabled="submitting" @click="emit('cancel')">{{ t('runs.undo.cancel') }}</Button>
      <Button variant="primary" :loading="submitting" @click="emit('confirm')">
        {{ submitting ? t('runs.undo.confirming') : t('runs.undo.confirm') }}
      </Button>
    </template>
  </Sheet>
</template>
