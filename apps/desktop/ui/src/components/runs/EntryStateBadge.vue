<script setup lang="ts">
import { computed } from 'vue';
import type { RunEntry } from '../../api/types.gen';
import { t } from '../../i18n';
import { formatSize } from '../../format';
import Badge from '../ui/Badge.vue';
import type { BadgeTone } from '../ui/types';

const props = defineProps<{ entry: RunEntry }>();

const view = computed<{ tone: BadgeTone; label: string }>(() => {
  const entry = props.entry;
  switch (entry.outcome) {
    case 'trashed': {
      const size = formatSize(entry.ticket.bytes_reclaimable);
      switch (entry.ticket.state?.kind ?? 'in_trash') {
        case 'restored':
          return { tone: 'ok', label: t('runs.detail.stateRestored') };
        case 'purged':
          return { tone: 'neutral', label: t('runs.detail.statePurged') };
        case 'gone':
          return { tone: 'neutral', label: t('runs.detail.stateGone') };
        case 'skipped':
          return { tone: 'danger', label: t('runs.detail.stateLeft') };
        default:
          return { tone: 'pending', label: t('runs.detail.outcomeTrashed', { size }) };
      }
    }
    case 'native_command_ran':
      return { tone: 'ok', label: t('runs.detail.outcomeNative', { code: entry.exit_status }) };
    case 'skipped':
      return {
        tone: 'neutral',
        label: t('runs.detail.outcomeSkipped', { reason: t(`runs.detail.skipReason.${entry.reason}`) }),
      };
    case 'failed':
      return { tone: 'danger', label: t('runs.detail.outcomeFailed', { code: entry.code }) };
  }
});
</script>

<template>
  <Badge :tone="view.tone">{{ view.label }}</Badge>
</template>
