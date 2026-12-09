<script setup lang="ts">
import { ChevronRight, History, RotateCcw, Trash2 } from 'lucide-vue-next';
import { computed, onMounted, ref } from 'vue';
import { RouterLink } from 'vue-router';
import { formatApiError } from '../../api/errors';
import {
  getRunDetail,
  listRuns,
  purgeTrash,
  undoRun,
  type PurgeReport,
  type RunSummary,
  type UndoReport,
} from '../../api/runs';
import { formatTime } from '../../format';
import { t, tp } from '../../i18n';
import { formatSize } from '../../format';
import RevealButton from '../reveal/RevealButton.vue';
import StateBlock from '../StateBlock.vue';
import Badge from '../ui/Badge.vue';
import Button from '../ui/Button.vue';
import EmptyState from '../ui/EmptyState.vue';
import PageHeader from '../ui/PageHeader.vue';
import {
  approvalLabelKey,
  canUndoRun,
  formatRelativeDate,
  formatUndoOutcomeLines,
  movedBytesForRun,
  trashedEntries,
  type TrashedEntry,
} from './historyHelpers';

interface RowUndoOutcome {
  kind: 'report' | 'error';
  lines: string[];
  hasFailure: boolean;
}

const runs = ref<RunSummary[]>([]);
const loading = ref(false);
const loadError = ref<string | null>(null);
const actionError = ref<string | null>(null);

const undoingRunId = ref<string | null>(null);
const undoOutcomes = ref<Record<string, RowUndoOutcome>>({});

/** The items of an expanded run, loaded the first time it opens. */
interface RowItems {
  state: 'loading' | 'ready' | 'error';
  items: TrashedEntry[];
}
const expanded = ref<Record<string, RowItems | undefined>>({});

async function toggleItems(run: RunSummary): Promise<void> {
  if (expanded.value[run.id]) {
    const next = { ...expanded.value };
    delete next[run.id];
    expanded.value = next;
    return;
  }
  expanded.value = { ...expanded.value, [run.id]: { state: 'loading', items: [] } };
  try {
    const detail = await getRunDetail(run.id);
    if (expanded.value[run.id]) {
      expanded.value = {
        ...expanded.value,
        [run.id]: { state: 'ready', items: trashedEntries(detail.entries) },
      };
    }
  } catch {
    if (expanded.value[run.id]) {
      expanded.value = { ...expanded.value, [run.id]: { state: 'error', items: [] } };
    }
  }
}

const purgeConfirmOpen = ref(false);
const purging = ref(false);
const purgeResult = ref<PurgeReport | null>(null);

const totalPendingTrash = computed(() =>
  runs.value.reduce((sum, run) => sum + run.pending_trash, 0),
);

async function fetchRuns(): Promise<void> {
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

async function handleUndo(run: RunSummary): Promise<void> {
  if (!canUndoRun(run) || undoingRunId.value !== null) {
    return;
  }
  undoingRunId.value = run.id;
  actionError.value = null;
  try {
    const report: UndoReport = await undoRun(run.id);
    undoOutcomes.value = {
      ...undoOutcomes.value,
      [run.id]: {
        kind: 'report',
        lines: formatUndoOutcomeLines(report),
        hasFailure: report.failed_count > 0,
      },
    };
    await fetchRuns();
  } catch (err) {
    undoOutcomes.value = {
      ...undoOutcomes.value,
      [run.id]: {
        kind: 'error',
        lines: [formatApiError(err, t('error.unknown'))],
        hasFailure: true,
      },
    };
  } finally {
    undoingRunId.value = null;
  }
}

function dismissUndoOutcome(runId: string): void {
  const next = { ...undoOutcomes.value };
  delete next[runId];
  undoOutcomes.value = next;
}

function openPurgeConfirm(): void {
  actionError.value = null;
  purgeResult.value = null;
  purgeConfirmOpen.value = true;
}

function cancelPurge(): void {
  if (purging.value) {
    return;
  }
  purgeConfirmOpen.value = false;
}

async function confirmPurge(): Promise<void> {
  if (purging.value) {
    return;
  }
  purging.value = true;
  actionError.value = null;
  try {
    const report = await purgeTrash();
    purgeResult.value = report;
    purgeConfirmOpen.value = false;
    await fetchRuns();
  } catch (err) {
    actionError.value = formatApiError(err, t('error.unknown'));
    purgeConfirmOpen.value = false;
  } finally {
    purging.value = false;
  }
}

onMounted(() => {
  void fetchRuns();
});
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-6 overflow-y-auto p-page" data-view="history">
    <PageHeader :title="t('history.title')" :subtitle="t('history.subtitle')">
      <template #actions>
        <Button
          variant="danger"
          :disabled="purging || totalPendingTrash === 0"
          data-action="empty-trash"
          @click="openPurgeConfirm"
        >
          <Trash2 class="size-3.5" :stroke-width="1.75" aria-hidden="true" />
          {{ t('history.purge.button') }}
        </Button>
      </template>
    </PageHeader>

    <div
      v-if="actionError"
      role="alert"
      class="rounded-control border border-danger-line bg-danger-soft px-4 py-3 text-body text-danger"
    >
      {{ actionError }}
    </div>

    <section
      v-if="purgeConfirmOpen"
      aria-live="polite"
      data-part="purge-confirm"
      class="rounded-card border border-danger-line bg-danger-soft px-4 py-3.5 transition-colors duration-150 ease-native"
    >
      <p class="text-body font-medium text-danger">{{ t('history.purge.confirmTitle') }}</p>
      <p class="mt-1 text-body text-text">{{ t('history.purge.confirmBody') }}</p>
      <p class="mt-1 text-caption text-muted">{{ t('history.purge.confirmNote') }}</p>
      <div class="mt-3 flex flex-wrap items-center gap-2">
        <Button
          variant="danger"
          size="sm"
          :loading="purging"
          data-action="purge-confirm"
          @click="confirmPurge"
        >
          {{ purging ? t('history.purge.confirming') : t('history.purge.confirm') }}
        </Button>
        <Button
          variant="secondary"
          size="sm"
          :disabled="purging"
          data-action="purge-cancel"
          @click="cancelPurge"
        >
          {{ t('history.purge.cancel') }}
        </Button>
      </div>
    </section>

    <section
      v-if="purgeResult"
      aria-live="polite"
      data-part="purge-result"
      class="flex items-start justify-between gap-4 rounded-card border border-line bg-surface px-4 py-3"
    >
      <div class="space-y-1 text-body text-text">
        <p class="font-medium">{{ t('history.purge.resultTitle') }}</p>
        <p>
          {{
            purgeResult.purged_items > 0
              ? tp('history.purge.resultPurged', purgeResult.purged_items, {
                  size: formatSize(purgeResult.freed_bytes),
                })
              : t('history.purge.resultNothing')
          }}
        </p>
        <p v-if="purgeResult.skipped_young > 0" class="text-caption text-muted">
          {{ tp('history.purge.resultSkippedYoung', purgeResult.skipped_young) }}
        </p>
        <p v-if="purgeResult.skipped_identity > 0" class="text-caption text-pending">
          {{ tp('history.purge.resultSkippedIdentity', purgeResult.skipped_identity) }}
        </p>
      </div>
      <Button variant="ghost" size="sm" @click="purgeResult = null">
        {{ t('history.purge.dismiss') }}
      </Button>
    </section>

    <StateBlock v-if="loading && runs.length === 0" kind="loading" :message="t('history.loading')" />

    <StateBlock
      v-else-if="loadError"
      kind="error"
      :title="t('history.errorTitle')"
      :message="loadError"
      :retry-label="t('history.retry')"
      @retry="fetchRuns"
    />

    <EmptyState
      v-else-if="runs.length === 0"
      :icon="History"
      :title="t('history.emptyTitle')"
      :body="t('history.emptyBody')"
    >
      <template #action>
        <RouterLink
          to="/"
          data-action="empty-scan-link"
          class="inline-flex h-7 items-center justify-center rounded-control bg-accent px-3 text-body font-medium text-accent-fg shadow-control transition-colors duration-150 ease-native hover:bg-accent-hover"
        >
          {{ t('history.emptyAction') }}
        </RouterLink>
      </template>
    </EmptyState>

    <ul
      v-else
      class="divide-y divide-line rounded-card border border-line bg-surface"
      data-part="history-list"
    >
      <li
        v-for="run in runs"
        :key="run.id"
        data-part="history-row"
        class="flex flex-col gap-2.5 px-card py-3.5 transition-colors duration-150 ease-native hover:bg-surface-2"
      >
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div class="flex min-w-0 items-start gap-1.5">
            <Button
              size="sm"
              variant="ghost"
              :aria-label="t(expanded[run.id] ? 'history.hideItems' : 'history.showItems')"
              :aria-expanded="expanded[run.id] !== undefined"
              :aria-controls="`items-${run.id}`"
              data-action="toggle-items"
              @click="toggleItems(run)"
            >
              <ChevronRight
                class="size-3.5 transition-transform duration-200 ease-native"
                :class="expanded[run.id] ? 'rotate-90' : ''"
                :stroke-width="1.75"
                aria-hidden="true"
              />
            </Button>
          <div class="min-w-0 space-y-1">
            <div class="flex flex-wrap items-center gap-x-2.5 gap-y-1 tabular-nums">
              <span class="text-body font-medium text-text" data-part="moved-size">
                {{ t('history.movedToTrash', { size: formatSize(movedBytesForRun(run)) }) }}
              </span>
              <span class="text-caption text-muted" data-part="item-count">
                {{ tp('history.itemCount', run.items) }}
              </span>
              <span
                v-if="approvalLabelKey(run.approved_by)"
                class="text-caption text-subtle"
                data-part="approval-label"
              >
                {{ t(approvalLabelKey(run.approved_by)!) }}
              </span>
              <Badge v-if="run.undone" tone="neutral" data-part="status-undone">
                {{ t('history.statusUndone') }}
              </Badge>
              <Badge v-else-if="run.status === 'failed'" tone="danger" data-part="status-failed">
                {{ t('history.statusFailed') }}
              </Badge>
            </div>

            <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-caption tabular-nums">
              <time
                :datetime="new Date(run.started_at).toISOString()"
                :title="formatTime(run.started_at)"
                class="text-muted"
                data-part="relative-date"
              >
                {{ formatRelativeDate(run.started_at) }}
              </time>
              <span class="text-subtle" aria-hidden="true">·</span>
              <span
                :class="run.pending_trash > 0 ? 'text-pending' : 'text-subtle'"
                data-part="pending-trash"
              >
                {{
                  run.pending_trash > 0
                    ? t('history.stillInTrash', { size: formatSize(run.pending_trash) })
                    : t('history.noneInTrash')
                }}
              </span>
            </div>
          </div>
          </div>

          <div v-if="canUndoRun(run)" class="shrink-0">
            <Button
              variant="secondary"
              size="sm"
              :loading="undoingRunId === run.id"
              :disabled="undoingRunId !== null && undoingRunId !== run.id"
              data-action="undo"
              @click="handleUndo(run)"
            >
              <RotateCcw
                v-if="undoingRunId !== run.id"
                class="size-3.5"
                :stroke-width="1.75"
                aria-hidden="true"
              />
              {{ undoingRunId === run.id ? t('history.undo.undoing') : t('history.undo.button') }}
            </Button>
          </div>
        </div>

        <div v-if="expanded[run.id]" :id="`items-${run.id}`" class="pl-8" data-part="run-items">
          <p v-if="expanded[run.id]!.state === 'loading'" class="text-caption text-muted">
            {{ t('history.itemsLoading') }}
          </p>
          <p v-else-if="expanded[run.id]!.state === 'error'" class="text-caption text-danger">
            {{ t('history.itemsError') }}
          </p>
          <p v-else-if="expanded[run.id]!.items.length === 0" class="text-caption text-muted">
            {{ t('history.noItems') }}
          </p>
          <ul v-else class="flex list-none flex-col">
            <li
              v-for="item in expanded[run.id]!.items"
              :key="item.itemId"
              class="flex min-h-[30px] items-center justify-between gap-3 border-t border-line first:border-t-0"
              data-part="run-item"
            >
              <span class="min-w-0 truncate text-body text-text">{{ item.title }}</span>
              <span class="flex shrink-0 items-center gap-2">
                <span class="text-caption tabular-nums text-muted">{{ formatSize(item.bytes) }}</span>
                <RevealButton
                  variant="icon"
                  :path="item.revealPath"
                  :run-id="run.id"
                  :title="item.title"
                  gone-key="history.revealGone"
                />
              </span>
            </li>
          </ul>
        </div>

        <div
          v-if="undoOutcomes[run.id]"
          aria-live="polite"
          data-part="undo-outcome"
          class="flex items-start justify-between gap-3 rounded-control border px-3 py-2 text-caption"
          :class="
            undoOutcomes[run.id]!.hasFailure
              ? 'border-danger-line bg-danger-soft text-danger'
              : 'border-ok-line bg-ok-soft text-ok'
          "
        >
          <div class="space-y-0.5">
            <p v-for="(line, idx) in undoOutcomes[run.id]!.lines" :key="idx">{{ line }}</p>
          </div>
          <Button variant="ghost" size="sm" @click="dismissUndoOutcome(run.id)">
            {{ t('history.undo.dismiss') }}
          </Button>
        </div>
      </li>
    </ul>

    <div class="mt-auto pt-2">
      <RouterLink
        to="/advanced/runs"
        data-part="technical-details"
        class="text-caption text-muted transition-colors duration-150 ease-native hover:text-text hover:underline"
      >
        {{ t('history.technicalDetails') }}
      </RouterLink>
    </div>
  </div>
</template>
