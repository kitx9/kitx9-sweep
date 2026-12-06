<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { formatApiError } from '../api/errors';
import {
  getRunDetail,
  listRuns,
  purgeTrash,
  undoRun,
  type PurgeReport,
  type RunDetail,
  type RunSummary,
  type UndoEntry,
  type UndoReport,
} from '../api/runs';
import PurgeConfirmDialog from '../components/PurgeConfirmDialog.vue';
import RunDetailPanel from '../components/RunDetailPanel.vue';
import UndoConfirmDialog from '../components/UndoConfirmDialog.vue';
import { formatBytes, t } from '../i18n';

const runs = ref<RunSummary[]>([]);
const loading = ref(false);
const loadError = ref<string | null>(null);
const actionError = ref<string | null>(null);

const detailOpen = ref(false);
const detailLoading = ref(false);
const detailError = ref<string | null>(null);
const activeDetail = ref<RunDetail | null>(null);
const activeRunId = ref<string | null>(null);

const undoTarget = ref<RunSummary | null>(null);
const undoing = ref(false);
const undoResult = ref<UndoReport | null>(null);

const purgeDialogOpen = ref(false);
const purging = ref(false);
const purgeResult = ref<PurgeReport | null>(null);

function formatLocalDateTime(ts: number): string {
  return new Date(ts).toLocaleString();
}

function undoEntryLabel(entry: UndoEntry): string {
  switch (entry.outcome) {
    case 'restored':
      return t('runs.undo.entryRestored');
    case 'gone':
      return t('runs.undo.entryGone');
    case 'not-undoable':
      return t('runs.undo.entryNotUndoable');
    case 'nothing-to-undo':
      return t('runs.undo.entryNothing');
    case 'failed':
      return t('runs.undo.entryFailed', { detail: entry.detail });
  }
}

async function fetchRuns() {
  loading.value = true;
  loadError.value = null;
  try {
    runs.value = await listRuns();
  } catch (err) {
    loadError.value = formatApiError(err, t('error.unknown'));
  } finally {
    loading.value = false;
  }
}

async function selectRun(run: RunSummary) {
  detailOpen.value = true;
  detailLoading.value = true;
  detailError.value = null;
  activeRunId.value = run.id;
  try {
    activeDetail.value = await getRunDetail(run.id);
  } catch (err) {
    activeDetail.value = null;
    detailError.value = formatApiError(err, t('error.unknown'));
  } finally {
    detailLoading.value = false;
  }
}

function closeDetail() {
  detailOpen.value = false;
  activeRunId.value = null;
  activeDetail.value = null;
  detailError.value = null;
}

function openUndoDialog(run: RunSummary) {
  if (run.undone) {
    return;
  }
  actionError.value = null;
  undoTarget.value = run;
}

function cancelUndo() {
  if (undoing.value) {
    return;
  }
  undoTarget.value = null;
}

async function confirmUndo() {
  const target = undoTarget.value;
  if (!target || target.undone || undoing.value) {
    return;
  }
  undoing.value = true;
  actionError.value = null;
  try {
    const report = await undoRun(target.id);
    undoResult.value = report;
    undoTarget.value = null;
    await fetchRuns();
    if (detailOpen.value && activeRunId.value === target.id) {
      const updated = runs.value.find((r) => r.id === target.id);
      if (updated) {
        await selectRun(updated);
      }
    }
  } catch (err) {
    actionError.value = formatApiError(err, t('error.unknown'));
    undoTarget.value = null;
  } finally {
    undoing.value = false;
  }
}

function openPurgeDialog() {
  actionError.value = null;
  purgeDialogOpen.value = true;
}

function cancelPurge() {
  if (purging.value) {
    return;
  }
  purgeDialogOpen.value = false;
}

async function confirmPurge(payload: { now: boolean }) {
  if (purging.value) {
    return;
  }
  purging.value = true;
  actionError.value = null;
  try {
    const report = await purgeTrash({ now: payload.now });
    purgeResult.value = report;
    purgeDialogOpen.value = false;
    await fetchRuns();
  } catch (err) {
    actionError.value = formatApiError(err, t('error.unknown'));
    purgeDialogOpen.value = false;
  } finally {
    purging.value = false;
  }
}

onMounted(() => {
  void fetchRuns();
});
</script>

<template>
  <div class="flex h-full min-h-0">
    <div class="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto p-6">
      <header class="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h1 class="text-xl font-semibold text-slate-900 dark:text-slate-100">
            {{ t('runs.title') }}
          </h1>
          <p class="mt-1 text-sm text-slate-600 dark:text-slate-400">
            {{ t('runs.subtitle') }}
          </p>
        </div>
        <div class="flex items-center gap-2">
          <button
            type="button"
            class="rounded-md border border-slate-300 bg-white px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:bg-slate-800"
            :disabled="loading"
            @click="fetchRuns"
          >
            {{ loading ? t('runs.refreshing') : t('runs.refresh') }}
          </button>
          <button
            type="button"
            class="rounded-md bg-rose-600 px-3.5 py-1.5 text-sm font-medium text-white hover:bg-rose-700 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-rose-500 dark:hover:bg-rose-400"
            :disabled="purging"
            @click="openPurgeDialog"
          >
            {{ t('runs.purgeButton') }}
          </button>
        </div>
      </header>

      <div
        v-if="actionError"
        role="alert"
        class="rounded-md border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-800 dark:border-rose-900 dark:bg-rose-950/50 dark:text-rose-200"
      >
        {{ actionError }}
      </div>

      <section
        v-if="undoResult"
        aria-live="polite"
        class="rounded-lg border border-blue-200 bg-blue-50/70 p-4 text-sm dark:border-blue-900 dark:bg-blue-950/40"
      >
        <div class="flex items-center justify-between gap-2">
          <h2 class="font-semibold text-blue-950 dark:text-blue-100">
            {{ t('runs.undo.resultTitle', { runId: undoResult.run_id }) }}
          </h2>
          <button
            type="button"
            class="rounded px-2 py-0.5 text-xs text-blue-800 hover:bg-blue-100 dark:text-blue-200 dark:hover:bg-blue-900/60"
            @click="undoResult = null"
          >
            {{ t('runs.undo.dismiss') }}
          </button>
        </div>
        <div class="mt-2 flex flex-wrap gap-3 text-xs font-medium tabular-nums">
          <span class="text-emerald-800 dark:text-emerald-300">
            {{ t('runs.undo.restored', { count: undoResult.restored_count }) }}
          </span>
          <span class="text-amber-800 dark:text-amber-300">
            {{ t('runs.undo.gone', { count: undoResult.gone_count }) }}
          </span>
          <span class="text-slate-700 dark:text-slate-300">
            {{ t('runs.undo.notUndoable', { count: undoResult.not_undoable_count }) }}
          </span>
          <span class="text-rose-800 dark:text-rose-300">
            {{ t('runs.undo.failed', { count: undoResult.failed_count }) }}
          </span>
        </div>
        <ul v-if="undoResult.entries.length > 0" class="mt-3 space-y-1 text-xs">
          <li
            v-for="entry in undoResult.entries"
            :key="`${entry.item_id}-${entry.path}`"
            class="flex items-center justify-between gap-3 rounded bg-white/80 px-2.5 py-1.5 dark:bg-slate-900/70"
          >
            <span class="truncate font-mono text-slate-800 dark:text-slate-200" :title="entry.path">
              {{ entry.path }}
            </span>
            <span class="shrink-0 font-medium text-slate-600 dark:text-slate-300">
              {{ undoEntryLabel(entry) }}
            </span>
          </li>
        </ul>
      </section>

      <section
        v-if="purgeResult"
        aria-live="polite"
        class="rounded-lg border border-emerald-200 bg-emerald-50/70 p-4 text-sm dark:border-emerald-900 dark:bg-emerald-950/40"
      >
        <div class="flex items-center justify-between gap-2">
          <h2 class="font-semibold text-emerald-950 dark:text-emerald-100">
            {{ t('runs.purge.resultTitle') }}
          </h2>
          <button
            type="button"
            class="rounded px-2 py-0.5 text-xs text-emerald-800 hover:bg-emerald-100 dark:text-emerald-200 dark:hover:bg-emerald-900/60"
            @click="purgeResult = null"
          >
            {{ t('runs.purge.dismiss') }}
          </button>
        </div>
        <p class="mt-1.5 text-xs text-emerald-900 dark:text-emerald-200">
          {{
            purgeResult.purged_items > 0
              ? t('runs.purge.resultPurged', {
                  items: purgeResult.purged_items,
                  bytes: formatBytes(purgeResult.freed_bytes),
                })
              : t('runs.purge.resultNothing')
          }}
        </p>
        <p
          v-if="purgeResult.skipped_young > 0"
          class="mt-1 text-xs text-emerald-800 dark:text-emerald-300"
        >
          {{ t('runs.purge.resultSkippedYoung', { count: purgeResult.skipped_young }) }}
        </p>
      </section>

      <div
        v-if="loading && runs.length === 0"
        class="flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-slate-300 py-16 text-sm text-slate-500 dark:border-slate-700 dark:text-slate-400"
      >
        {{ t('runs.loading') }}
      </div>

      <div
        v-else-if="loadError"
        role="alert"
        class="flex flex-col items-start gap-3 rounded-lg border border-rose-200 bg-rose-50 p-5 dark:border-rose-900 dark:bg-rose-950/50"
      >
        <div class="text-sm font-semibold text-rose-900 dark:text-rose-100">
          {{ t('runs.errorTitle') }}
        </div>
        <p class="text-sm text-rose-800 dark:text-rose-200">{{ loadError }}</p>
        <button
          type="button"
          class="rounded-md bg-rose-700 px-3 py-1.5 text-xs font-medium text-white hover:bg-rose-800 dark:bg-rose-600 dark:hover:bg-rose-500"
          @click="fetchRuns"
        >
          {{ t('runs.retry') }}
        </button>
      </div>

      <div
        v-else-if="runs.length === 0"
        class="flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-slate-300 py-16 text-sm text-slate-500 dark:border-slate-700 dark:text-slate-400"
      >
        {{ t('runs.empty') }}
      </div>

      <div
        v-else
        class="overflow-x-auto rounded-lg border border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-900"
      >
        <table class="w-full border-collapse text-left text-sm">
          <thead
            class="border-b border-slate-200 bg-slate-50 text-xs font-medium text-slate-600 dark:border-slate-800 dark:bg-slate-800/60 dark:text-slate-300"
          >
            <tr>
              <th class="px-3 py-2.5">{{ t('runs.columns.id') }}</th>
              <th class="px-3 py-2.5">{{ t('runs.columns.date') }}</th>
              <th class="px-3 py-2.5">{{ t('runs.columns.plan') }}</th>
              <th class="px-3 py-2.5">{{ t('runs.columns.approvedBy') }}</th>
              <th class="px-3 py-2.5 text-right">{{ t('runs.columns.items') }}</th>
              <th class="px-3 py-2.5 text-right">{{ t('runs.columns.freed') }}</th>
              <th class="px-3 py-2.5 text-right">{{ t('runs.columns.pendingTrash') }}</th>
              <th class="px-3 py-2.5">{{ t('runs.columns.undone') }}</th>
              <th class="px-3 py-2.5 text-right">{{ t('runs.columns.actions') }}</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-slate-200 dark:divide-slate-800">
            <tr
              v-for="run in runs"
              :key="run.id"
              class="cursor-pointer transition hover:bg-slate-50 dark:hover:bg-slate-800/40"
              :class="activeRunId === run.id ? 'bg-blue-50/70 dark:bg-blue-950/30' : ''"
              @click="selectRun(run)"
            >
              <td class="whitespace-nowrap px-3 py-2.5 font-mono text-xs font-medium text-slate-900 dark:text-slate-100">
                {{ run.id }}
              </td>
              <td class="whitespace-nowrap px-3 py-2.5 text-xs tabular-nums text-slate-700 dark:text-slate-300">
                {{ formatLocalDateTime(run.started_at) }}
              </td>
              <td
                class="whitespace-nowrap px-3 py-2.5 font-mono text-xs text-slate-600 dark:text-slate-400"
                :title="run.plan_hash"
              >
                {{ run.plan_hash.slice(0, 12) }}
              </td>
              <td class="whitespace-nowrap px-3 py-2.5 font-mono text-xs text-slate-700 dark:text-slate-300">
                {{ run.approved_by ?? t('runs.approvedUnknown') }}
              </td>
              <td class="whitespace-nowrap px-3 py-2.5 text-right font-mono text-xs tabular-nums text-slate-900 dark:text-slate-100">
                {{ run.items }}
              </td>
              <td class="whitespace-nowrap px-3 py-2.5 text-right font-mono text-xs tabular-nums text-slate-900 dark:text-slate-100">
                {{ formatBytes(run.freed) }}
              </td>
              <td class="whitespace-nowrap px-3 py-2.5 text-right font-mono text-xs tabular-nums text-slate-900 dark:text-slate-100">
                {{ formatBytes(run.pending_trash) }}
              </td>
              <td class="whitespace-nowrap px-3 py-2.5 text-xs">
                <span
                  class="inline-block rounded-full px-2 py-0.5 text-[11px] font-medium"
                  :class="
                    run.undone
                      ? 'bg-slate-200 text-slate-700 dark:bg-slate-800 dark:text-slate-300'
                      : 'bg-emerald-100 text-emerald-800 dark:bg-emerald-950/60 dark:text-emerald-300'
                  "
                >
                  {{ run.undone ? t('runs.undoneYes') : t('runs.undoneNo') }}
                </span>
              </td>
              <td class="whitespace-nowrap px-3 py-2.5 text-right" @click.stop>
                <div class="inline-flex items-center gap-1.5">
                  <button
                    type="button"
                    class="rounded border border-slate-200 px-2 py-1 text-xs text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
                    @click="selectRun(run)"
                  >
                    {{ t('runs.detailsButton') }}
                  </button>
                  <button
                    type="button"
                    class="rounded border border-slate-200 px-2 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:cursor-not-allowed disabled:opacity-40 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
                    :disabled="run.undone"
                    :title="run.undone ? t('runs.undoneDisabledTitle') : undefined"
                    @click="openUndoDialog(run)"
                  >
                    {{ t('runs.undoButton') }}
                  </button>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>

    <RunDetailPanel
      v-if="detailOpen"
      :loading="detailLoading"
      :error="detailError"
      :detail="activeDetail"
      @close="closeDetail"
      @undo="openUndoDialog"
    />

    <UndoConfirmDialog
      v-if="undoTarget"
      :run="undoTarget"
      :submitting="undoing"
      @cancel="cancelUndo"
      @confirm="confirmUndo"
    />

    <PurgeConfirmDialog
      v-if="purgeDialogOpen"
      :submitting="purging"
      @cancel="cancelPurge"
      @confirm="confirmPurge"
    />
  </div>
</template>
