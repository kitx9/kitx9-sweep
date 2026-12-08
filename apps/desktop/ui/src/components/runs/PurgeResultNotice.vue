<script setup lang="ts">
import type { PurgeReport } from '../../api/runs';
import { t, tp } from '../../i18n';
import { formatSize } from '../../format';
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
            ? tp('runs.purge.resultPurged', report.purged_items, { items: report.purged_items, bytes: formatSize(report.freed_bytes) })
            : t('runs.purge.resultNothing')
        }}
      </p>
      <p v-if="report.skipped_young > 0" class="text-xs text-muted">
        {{ tp('runs.purge.resultSkippedYoung', report.skipped_young) }}
      </p>
      <p v-if="report.skipped_identity > 0" class="text-xs text-pending">
        {{ tp('runs.purge.resultSkippedIdentity', report.skipped_identity) }}
      </p>
    </div>
  </Card>
</template>
