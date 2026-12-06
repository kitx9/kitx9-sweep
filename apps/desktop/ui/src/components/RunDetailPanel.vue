<script setup lang="ts">
import type { RunDetail } from '../api/runs';
import type { RunEntry } from '../api/types.gen';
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

function formatDateTime(ts: number): string {
  return new Date(ts).toLocaleString();
}

function outcomeLabel(entry: RunEntry): string {
  switch (entry.outcome) {
    case 'trashed':
      return t('runs.detail.outcomeTrashed', {
        size: formatBytes(entry.ticket.bytes_reclaimable),
      });
    case 'native-command-ran':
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
      return 'bg-sky-100 text-sky-800 dark:bg-sky-950/60 dark:text-sky-300';
    case 'native-command-ran':
      return 'bg-emerald-100 text-emerald-800 dark:bg-emerald-950/60 dark:text-emerald-300';
    case 'skipped':
      return 'bg-amber-100 text-amber-800 dark:bg-amber-950/60 dark:text-amber-300';
    case 'failed':
      return 'bg-rose-100 text-rose-800 dark:bg-rose-950/60 dark:text-rose-300';
  }
}
</script>

<template>
  <aside
    class="flex w-96 shrink-0 flex-col border-l border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900"
    aria-label="Run details"
  >
    <div class="flex items-center justify-between border-b border-slate-200 pb-3 dark:border-slate-800">
      <h2 class="text-sm font-semibold text-slate-900 dark:text-slate-100">
        {{ t('runs.detail.title') }}
      </h2>
      <button
        type="button"
        class="rounded px-2 py-1 text-xs text-slate-500 hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
        @click="emit('close')"
      >
        {{ t('runs.detail.close') }}
      </button>
    </div>

    <div v-if="loading" class="py-8 text-sm text-slate-500 dark:text-slate-400">
      {{ t('runs.detail.loading') }}
    </div>

    <div
      v-else-if="error"
      role="alert"
      class="mt-4 rounded-md border border-rose-200 bg-rose-50 p-3 text-xs text-rose-800 dark:border-rose-900 dark:bg-rose-950/50 dark:text-rose-200"
    >
      {{ error }}
    </div>

    <div v-else-if="detail" class="mt-4 flex flex-col gap-4 overflow-y-auto text-sm">
      <div class="flex items-start justify-between gap-2">
        <div class="min-w-0">
          <div class="text-xs font-medium text-slate-500 dark:text-slate-400">
            {{ t('runs.detail.id') }}
          </div>
          <div class="mt-0.5 break-all font-mono text-xs font-semibold text-slate-900 dark:text-slate-100">
            {{ detail.id }}
          </div>
        </div>
        <button
          type="button"
          class="shrink-0 rounded-md border border-slate-300 bg-white px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-40 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:bg-slate-800"
          :disabled="detail.undone"
          :title="detail.undone ? t('runs.undoneDisabledTitle') : undefined"
          @click="emit('undo', detail)"
        >
          {{ t('runs.undoButton') }}
        </button>
      </div>

      <div class="grid grid-cols-2 gap-2 rounded-md bg-slate-50 p-2.5 text-xs dark:bg-slate-800/60">
        <div>
          <div class="text-slate-500 dark:text-slate-400">{{ t('runs.detail.freed') }}</div>
          <div class="mt-0.5 font-semibold tabular-nums text-slate-900 dark:text-slate-100">
            {{ formatBytes(detail.freed) }}
          </div>
        </div>
        <div>
          <div class="text-slate-500 dark:text-slate-400">{{ t('runs.detail.pendingTrash') }}</div>
          <div class="mt-0.5 font-semibold tabular-nums text-slate-900 dark:text-slate-100">
            {{ formatBytes(detail.pending_trash) }}
          </div>
        </div>
        <div>
          <div class="text-slate-500 dark:text-slate-400">{{ t('runs.detail.status') }}</div>
          <div class="mt-0.5 font-medium text-slate-900 dark:text-slate-100">
            {{ t(`runs.status.${detail.status}`) }}
          </div>
        </div>
        <div>
          <div class="text-slate-500 dark:text-slate-400">{{ t('runs.detail.approvedBy') }}</div>
          <div class="mt-0.5 font-mono text-slate-900 dark:text-slate-100">
            {{ detail.approved_by ?? t('runs.approvedUnknown') }}
          </div>
        </div>
      </div>

      <div class="space-y-2 text-xs">
        <div>
          <span class="font-medium text-slate-500 dark:text-slate-400">{{ t('runs.detail.startedAt') }}: </span>
          <span class="text-slate-800 dark:text-slate-200">{{ formatDateTime(detail.started_at) }}</span>
        </div>
        <div v-if="detail.finished_at">
          <span class="font-medium text-slate-500 dark:text-slate-400">{{ t('runs.detail.finishedAt') }}: </span>
          <span class="text-slate-800 dark:text-slate-200">{{ formatDateTime(detail.finished_at) }}</span>
        </div>
        <div>
          <div class="font-medium text-slate-500 dark:text-slate-400">{{ t('runs.detail.planHash') }}</div>
          <div class="mt-0.5 break-all font-mono text-[11px] text-slate-700 dark:text-slate-300">
            {{ detail.plan_hash }}
          </div>
        </div>
      </div>

      <div>
        <div class="text-xs font-medium text-slate-500 dark:text-slate-400">
          {{ t('runs.detail.entriesTitle') }} ({{ detail.entries.length }})
        </div>
        <div
          v-if="detail.entries.length === 0"
          class="mt-2 rounded bg-slate-50 px-3 py-2 text-xs text-slate-500 dark:bg-slate-800/60 dark:text-slate-400"
        >
          {{ t('runs.detail.noEntries') }}
        </div>
        <ul v-else class="mt-2 space-y-2">
          <li
            v-for="entry in detail.entries"
            :key="`${entry.item_id}-${entry.path}`"
            class="rounded-md border border-slate-200 p-2.5 text-xs dark:border-slate-800"
          >
            <div class="break-all font-mono text-slate-900 dark:text-slate-100">
              {{ entry.path }}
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

    <div v-else class="py-8 text-xs text-slate-500 dark:text-slate-400">
      {{ t('runs.detail.empty') }}
    </div>
  </aside>
</template>
