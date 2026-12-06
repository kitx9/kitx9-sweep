<script setup lang="ts">
import type { UndoEntry, UndoReport } from '../../api/runs';
import { formatPath } from '../../format';
import { t } from '../../i18n';
import Button from '../ui/Button.vue';
import Card from '../ui/Card.vue';

defineProps<{ report: UndoReport }>();
const emit = defineEmits<{ dismiss: [] }>();

function entryLabel(entry: UndoEntry): string {
  switch (entry.outcome) {
    case 'restored':
      return t('runs.undo.entryRestored');
    case 'already_restored':
      return t('runs.undo.entryAlreadyRestored');
    case 'skipped':
      return t('runs.undo.entryLeftInTrash');
    case 'gone':
      return t('runs.undo.entryGone');
    case 'not_undoable':
      return t('runs.undo.entryNotUndoable');
    case 'nothing_to_undo':
      return t('runs.undo.entryNothing');
    case 'failed':
      return t('runs.undo.entryFailed', { detail: entry.detail });
  }
}
</script>

<template>
  <Card :title="t('runs.undo.resultTitle', { runId: report.run_id })">
    <template #actions>
      <Button variant="ghost" size="sm" @click="emit('dismiss')">{{ t('runs.undo.dismiss') }}</Button>
    </template>
    <div aria-live="polite" class="flex flex-wrap gap-x-4 gap-y-1 text-xs tabular-nums text-muted">
      <span class="text-ok">{{ t('runs.undo.restored', { count: report.restored_count }) }}</span>
      <span>{{ t('runs.undo.gone', { count: report.gone_count }) }}</span>
      <span>{{ t('runs.undo.notUndoable', { count: report.not_undoable_count }) }}</span>
      <span v-if="report.skipped_count > 0" class="text-pending">
        {{ t('runs.undo.leftInTrash', { count: report.skipped_count }) }}
      </span>
      <span :class="report.failed_count > 0 ? 'text-danger' : ''">
        {{ t('runs.undo.failed', { count: report.failed_count }) }}
      </span>
    </div>
    <ul v-if="report.entries.length > 0" class="mt-3 divide-y divide-line text-xs">
      <li
        v-for="entry in report.entries"
        :key="`${entry.item_id}-${entry.path}`"
        class="flex items-center justify-between gap-3 py-1.5"
      >
        <span class="truncate font-mono text-text" :title="entry.path">{{ formatPath(entry.path) }}</span>
        <span class="shrink-0 text-muted">{{ entryLabel(entry) }}</span>
      </li>
    </ul>
  </Card>
</template>
