<script setup lang="ts">
import type { RunDetail } from '../api/runs';
import type { RunEntry } from '../api/types.gen';
import { formatPath, formatTime } from '../format';
import { formatBytes, t } from '../i18n';

defineProps<{
  loading: boolean;
  error: string | null;
  detail: RunDetail | null;
}>();

const emit = defineEmits<{
  close: [];
  undo: [detail: RunDetail];
}>();

function outcomeLabel(entry: RunEntry): string {
  switch (entry.outcome) {
    case 'trashed':
      return t('runs.detail.outcomeTrashed', {
        size: formatBytes(entry.ticket.bytes_reclaimable),
      });
    case 'native_command_ran':
      return t('runs.detail.outcomeNative', { code: entry.exit_status });
    case 'skipped':
      return t('runs.detail.outcomeSkipped', {
        reason: t(`runs.detail.skipReason.${entry.reason}`),
      });
    case 'failed':
      return t('runs.detail.outcomeFailed', { code: entry.code });
  }
}

function outcomeBadgeClass(outcome: RunEntry['outcome']): string {
  switch (outcome) {
    case 'trashed':
      return 'bg-pending-soft text-pending';
    case 'native_command_ran':
      return 'bg-ok-soft text-ok';
    case 'skipped':
      return 'bg-surface-3 text-muted';
    case 'failed':
      return 'bg-danger-soft text-danger';
  }
}
</script>

<template>
  <aside
    class="flex w-96 shrink-0 flex-col border-l border-line bg-surface p-4"
    :aria-label="t('runs.detail.title')"
  >
    <div class="flex items-center justify-between border-b border-line pb-3">
      <h2 class="text-sm font-semibold text-text">
        {{ t('runs.detail.title') }}
      </h2>
      <button
        type="button"
        class="rounded px-2 py-1 text-xs text-subtle hover:bg-surface-2 hover:text-text"
        @click="emit('close')"
      >
        {{ t('runs.detail.close') }}
      </button>
    </div>

    <div v-if="loading" class="py-8 text-sm text-subtle">
      {{ t('runs.detail.loading') }}
    </div>

    <div
      v-else-if="error"
      role="alert"
      class="mt-4 rounded-md border border-danger-line bg-danger-soft p-3 text-xs text-danger"
    >
      {{ error }}
    </div>

    <div v-else-if="detail" class="mt-4 flex flex-col gap-4 overflow-y-auto text-sm">
      <div class="flex items-start justify-between gap-2">
        <div class="min-w-0">
          <div class="text-xs font-medium text-subtle">
            {{ t('runs.detail.id') }}
          </div>
          <div class="mt-0.5 break-all font-mono text-xs font-semibold text-text">
            {{ detail.id }}
          </div>
        </div>
        <button
          type="button"
          class="shrink-0 rounded-md border border-line-strong bg-surface px-2.5 py-1 text-xs font-medium text-muted hover:bg-surface-2 disabled:cursor-not-allowed disabled:opacity-40"
          :disabled="detail.undone"
          :title="detail.undone ? t('runs.undoneDisabledTitle') : undefined"
          @click="emit('undo', detail)"
        >
          {{ t('runs.undoButton') }}
        </button>
      </div>

      <div class="grid grid-cols-2 gap-2 rounded-md bg-surface-2 p-2.5 text-xs">
        <div>
          <div class="text-subtle">{{ t('runs.detail.freed') }}</div>
          <div class="mt-0.5 font-semibold tabular-nums text-text">
            {{ formatBytes(detail.freed) }}
          </div>
        </div>
        <div>
          <div class="text-subtle">{{ t('runs.detail.pendingTrash') }}</div>
          <div class="mt-0.5 font-semibold tabular-nums text-text">
            {{ formatBytes(detail.pending_trash) }}
          </div>
        </div>
        <div>
          <div class="text-subtle">{{ t('runs.detail.status') }}</div>
          <div class="mt-0.5 font-medium text-text">
            {{ t(`runs.status.${detail.status}`) }}
          </div>
        </div>
        <div>
          <div class="text-subtle">{{ t('runs.detail.approvedBy') }}</div>
          <div class="mt-0.5 font-mono text-text">
            {{ detail.approved_by ?? t('runs.approvedUnknown') }}
          </div>
        </div>
      </div>

      <div class="space-y-2 text-xs">
        <div>
          <span class="font-medium text-subtle">{{ t('runs.detail.startedAt') }}: </span>
          <span class="text-text">{{ formatTime(detail.started_at) }}</span>
        </div>
        <div v-if="detail.finished_at">
          <span class="font-medium text-subtle">{{ t('runs.detail.finishedAt') }}: </span>
          <span class="text-text">{{ formatTime(detail.finished_at) }}</span>
        </div>
        <div>
          <div class="font-medium text-subtle">{{ t('runs.detail.planHash') }}</div>
          <div class="mt-0.5 break-all font-mono text-[11px] text-muted">
            {{ detail.plan_hash }}
          </div>
        </div>
      </div>

      <div>
        <div class="text-xs font-medium text-subtle">
          {{ t('runs.detail.entriesTitle') }} ({{ detail.entries.length }})
        </div>
        <div
          v-if="detail.entries.length === 0"
          class="mt-2 rounded bg-surface-2 px-3 py-2 text-xs text-subtle"
        >
          {{ t('runs.detail.noEntries') }}
        </div>
        <ul v-else class="mt-2 space-y-2">
          <li
            v-for="entry in detail.entries"
            :key="`${entry.item_id}-${entry.path}`"
            class="rounded-md border border-line p-2.5 text-xs"
          >
            <div class="break-all font-mono text-text">
              {{ formatPath(entry.path) }}
            </div>
            <div class="mt-1.5">
              <span
                class="inline-block rounded px-1.5 py-0.5 text-[11px] font-medium"
                :class="outcomeBadgeClass(entry.outcome)"
              >
                {{ outcomeLabel(entry) }}
              </span>
            </div>
          </li>
        </ul>
      </div>
    </div>

    <div v-else class="py-8 text-xs text-subtle">
      {{ t('runs.detail.empty') }}
    </div>
  </aside>
</template>
