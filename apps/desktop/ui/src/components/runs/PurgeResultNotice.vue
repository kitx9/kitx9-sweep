<script setup lang="ts">
import type { PurgeReport } from '../../api/runs';
import { formatBytes, t } from '../../i18n';
import Button from '../ui/Button.vue';
import Card from '../ui/Card.vue';

defineProps<{ report: PurgeReport }>();
const emit = defineEmits<{ dismiss: [] }>();
</script>

<template>
  <Card :title="t('runs.purge.resultTitle')">
    <template #actions>
      <Button variant="ghost" size="sm" @click="emit('dismiss')">{{ t('runs.purge.dismiss') }}</Button>
    </template>
    <div aria-live="polite" class="space-y-1 text-sm text-text">
      <p>
        {{
          report.purged_items > 0
            ? t('runs.purge.resultPurged', { items: report.purged_items, bytes: formatBytes(report.freed_bytes) })
            : t('runs.purge.resultNothing')
        }}
      </p>
      <p v-if="report.skipped_young > 0" class="text-xs text-muted">
        {{ t('runs.purge.resultSkippedYoung', { count: report.skipped_young }) }}
      </p>
      <p v-if="report.skipped_identity > 0" class="text-xs text-pending">
        {{ t('runs.purge.resultSkippedIdentity', { count: report.skipped_identity }) }}
      </p>
    </div>
  </Card>
</template>
