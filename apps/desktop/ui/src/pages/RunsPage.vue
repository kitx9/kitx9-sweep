<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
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
import StateBlock from '../components/StateBlock.vue';
import { formatPath, formatTime } from '../format';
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

function undoEntryLabel(entry: UndoEntry): string {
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

async function confirmPurge() {
  if (purging.value) {
    return;
  }
  purging.value = true;
  actionError.value = null;
  try {
    const report = await purgeTrash();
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

// With the details panel open the table drops the columns the panel repeats
// (plan, approved by), so the actions column is never cut off.
const compact = computed(() => activeRunId.value !== null);

onMounted(() => {
  void fetchRuns();
});
</script>

<template>
  <div class="flex h-full min-h-0">
    <div class="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto p-6">
      <header class="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h1 class="text-xl font-semibold text-text">
            {{ t('runs.title') }}
          </h1>
          <p class="mt-1 text-sm text-muted">
            {{ t('runs.subtitle') }}
          </p>
        </div>
        <div class="flex items-center gap-2">
          <button
            type="button"
            class="rounded-md border border-line-strong bg-surface px-3 py-1.5 text-sm font-medium text-muted hover:bg-surface-2 disabled:opacity-50"
            :disabled="loading"
            @click="fetchRuns"
          >
            {{ loading ? t('runs.refreshing') : t('runs.refresh') }}
          </button>
          <button
            type="button"
            class="rounded-md bg-danger-solid px-3.5 py-1.5 text-sm font-medium text-danger-fg hover:bg-danger-hover disabled:cursor-not-allowed disabled:opacity-50"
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
        class="rounded-md border border-danger-line bg-danger-soft px-4 py-3 text-sm text-danger"
      >
        {{ actionError }}
      </div>

      <section
        v-if="undoResult"
        aria-live="polite"
        class="rounded-lg border border-accent-line bg-accent-soft p-4 text-sm"
      >
        <div class="flex items-center justify-between gap-2">
          <h2 class="font-semibold text-accent-strong">
            {{ t('runs.undo.resultTitle', { runId: undoResult.run_id }) }}
          </h2>
          <button
            type="button"
            class="rounded px-2 py-0.5 text-xs text-accent-strong hover:bg-accent-soft"
            @click="undoResult = null"
          >
            {{ t('runs.undo.dismiss') }}
          </button>
        </div>
        <div class="mt-2 flex flex-wrap gap-3 text-xs font-medium tabular-nums">
          <span class="text-ok">
            {{ t('runs.undo.restored', { count: undoResult.restored_count }) }}
          </span>
          <span class="text-muted">
            {{ t('runs.undo.gone', { count: undoResult.gone_count }) }}
          </span>
          <span class="text-muted">
            {{ t('runs.undo.notUndoable', { count: undoResult.not_undoable_count }) }}
          </span>
          <span v-if="undoResult.skipped_count > 0" class="text-pending">
            {{ t('runs.undo.leftInTrash', { count: undoResult.skipped_count }) }}
          </span>
          <span class="text-danger">
            {{ t('runs.undo.failed', { count: undoResult.failed_count }) }}
          </span>
        </div>
        <ul v-if="undoResult.entries.length > 0" class="mt-3 space-y-1 text-xs">
          <li
            v-for="entry in undoResult.entries"
            :key="`${entry.item_id}-${entry.path}`"
            class="flex items-center justify-between gap-3 rounded bg-surface px-2.5 py-1.5"
          >
            <span class="truncate font-mono text-text" :title="entry.path">
              {{ formatPath(entry.path) }}
            </span>
            <span class="shrink-0 font-medium text-muted">
              {{ undoEntryLabel(entry) }}
            </span>
          </li>
        </ul>
      </section>

      <section
        v-if="purgeResult"
        aria-live="polite"
        class="rounded-lg border border-ok-line bg-ok-soft p-4 text-sm"
      >
        <div class="flex items-center justify-between gap-2">
          <h2 class="font-semibold text-ok">
            {{ t('runs.purge.resultTitle') }}
          </h2>
          <button
            type="button"
            class="rounded px-2 py-0.5 text-xs text-ok hover:bg-ok-soft"
            @click="purgeResult = null"
          >
            {{ t('runs.purge.dismiss') }}
          </button>
        </div>
        <p class="mt-1.5 text-xs text-ok">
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
          class="mt-1 text-xs text-pending"
        >
          {{ t('runs.purge.resultSkippedYoung', { count: purgeResult.skipped_young }) }}
        </p>
        <p
          v-if="purgeResult.skipped_identity > 0"
          class="mt-1 text-xs text-pending"
        >
          {{ t('runs.purge.resultSkippedIdentity', { count: purgeResult.skipped_identity }) }}
        </p>
      </section>

      <StateBlock v-if="loading && runs.length === 0" kind="loading" :message="t('runs.loading')" />

      <StateBlock
  v-else-if="loadError"
  kind="error"
  :title="t('runs.errorTitle')"
  :message="loadError"
  :retry-label="t('runs.retry')"
  @retry="fetchRuns"
/>

      <StateBlock v-else-if="runs.length === 0" kind="empty" :message="t('runs.empty')" />

      <div
        v-else
        class="overflow-x-auto rounded-lg border border-line bg-surface"
      >
        <table class="w-full border-collapse text-left text-sm">
          <thead
            class="border-b border-line bg-surface-2 text-xs font-medium text-muted"
          >
            <tr>
              <th class="px-2 py-2.5">{{ t('runs.columns.id') }}</th>
              <th class="px-2 py-2.5">{{ t('runs.columns.date') }}</th>
              <th class="px-2 py-2.5" :class="{ hidden: compact }">{{ t('runs.columns.plan') }}</th>
              <th class="px-2 py-2.5" :class="{ hidden: compact }">{{ t('runs.columns.approvedBy') }}</th>
              <th class="px-2 py-2.5 text-right">{{ t('runs.columns.items') }}</th>
              <th class="px-2 py-2.5 text-right">{{ t('runs.columns.freed') }}</th>
              <th class="px-2 py-2.5 text-right">{{ t('runs.columns.pendingTrash') }}</th>
              <th class="px-2 py-2.5">{{ t('runs.columns.undone') }}</th>
              <th class="px-2 py-2.5 text-right">{{ t('runs.columns.actions') }}</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-line">
            <tr
              v-for="run in runs"
              :key="run.id"
              class="cursor-pointer transition hover:bg-surface-2"
              :class="activeRunId === run.id ? 'bg-accent-soft' : ''"
              @click="selectRun(run)"
            >
              <td class="whitespace-nowrap px-2 py-2.5 font-mono text-xs font-medium text-text">
                {{ run.id }}
              </td>
              <td class="px-2 py-2.5 text-xs tabular-nums text-muted" data-testid="run-date-cell">
                {{ formatTime(run.started_at) }}
              </td>
              <td
                class="whitespace-nowrap px-2 py-2.5 font-mono text-xs text-muted"
                :class="{ hidden: compact }"
                :title="run.plan_hash"
              >
                {{ run.plan_hash.slice(0, 12) }}
              </td>
              <td class="whitespace-nowrap px-2 py-2.5 font-mono text-xs text-muted" :class="{ hidden: compact }">
                {{ run.approved_by ?? t('runs.approvedUnknown') }}
              </td>
              <td class="whitespace-nowrap px-2 py-2.5 text-right font-mono text-xs tabular-nums text-text">
                {{ run.items }}
              </td>
              <td class="whitespace-nowrap px-2 py-2.5 text-right font-mono text-xs tabular-nums text-text">
                {{ formatBytes(run.freed) }}
              </td>
              <td class="whitespace-nowrap px-2 py-2.5 text-right font-mono text-xs tabular-nums text-text">
                {{ formatBytes(run.pending_trash) }}
              </td>
              <td class="whitespace-nowrap px-2 py-2.5 text-xs">
                <span
                  class="inline-block rounded-full px-2 py-0.5 text-[11px] font-medium"
                  :class="
                    run.undone
                      ? 'bg-accent-soft text-accent-strong'
                      : 'bg-surface-3 text-muted'
                  "
                >
                  {{ run.undone ? t('runs.undoneYes') : t('runs.undoneNo') }}
                </span>
              </td>
              <td class="whitespace-nowrap px-2 py-2.5 text-right" @click.stop>
                <div class="inline-flex items-center gap-1.5">
                  <button
                    type="button"
                    class="rounded border border-line px-2 py-1 text-xs text-muted hover:bg-surface-2"
                    @click="selectRun(run)"
                  >
                    {{ t('runs.detailsButton') }}
                  </button>
                  <button
                    type="button"
                    class="rounded border border-line px-2 py-1 text-xs font-medium text-muted hover:bg-surface-2 disabled:cursor-not-allowed disabled:opacity-40"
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
