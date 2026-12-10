<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { RouterLink } from 'vue-router';
import { formatApiError } from '../../api/errors';
import { listRuns, purgeTrash, undoRun, type PurgeReport, type RunSummary } from '../../api/runs';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { useToolbarText } from '../../composables/useToolbar';
import { formatSize } from '../../format';
import { t, tp } from '../../i18n';
import { Icon } from '../icons';
import ToolbarActions from '../shell/ToolbarActions.vue';
import StateBlock from '../StateBlock.vue';
import Button from '../ui/Button.vue';
import EmptyState from '../ui/EmptyState.vue';
import EmptyTrashSheet from './EmptyTrashSheet.vue';
import HistoryRow from './HistoryRow.vue';
import HistoryToast from './HistoryToast.vue';
import { canUndoRun, formatUndoOutcomeLines, groupByDay } from './historyHelpers';

const flow = useCleanFlow();

const runs = ref<RunSummary[]>([]);
const loading = ref(true);
const loadError = ref<string | null>(null);
const actionError = ref<string | null>(null);

const toast = ref<string[] | null>(null);
const undoingRunId = ref<string | null>(null);
const undoFailures = ref<Record<string, string[] | undefined>>({});

const confirmingPurge = ref(false);
const purging = ref(false);

const groups = computed(() => groupByDay(runs.value));
const inTrash = computed(() => runs.value.filter(canUndoRun));
const inTrashBytes = computed(() => inTrash.value.reduce((sum, run) => sum + run.pending_trash, 0));

// The toolbar says how much of past cleans is still in the Trash.
useToolbarText(() => {
  if (loading.value && runs.value.length === 0) return {};
  if (loadError.value) return {};
  return {
    subtitle:
      inTrash.value.length > 0
        ? tp('history.toolbarSub', inTrash.value.length, { size: formatSize(inTrashBytes.value) })
        : t('history.toolbarSubNone'),
  };
});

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

function setFailure(runId: string, lines: string[] | undefined): void {
  undoFailures.value = { ...undoFailures.value, [runId]: lines };
}

async function undo(run: RunSummary): Promise<void> {
  if (!canUndoRun(run) || undoingRunId.value !== null) {
    return;
  }
  undoingRunId.value = run.id;
  actionError.value = null;
  setFailure(run.id, undefined);
  try {
    const report = await undoRun(run.id);
    // The last clean, undone from here: the Cleaned page and its banner follow.
    if (flow.state.result?.run_id === run.id) {
      flow.setUndoReport(report);
      flow.closeUndoBanner();
    }
    const lines = formatUndoOutcomeLines(report);
    if (report.failed_count > 0) {
      // A failure stays on its row until dismissed.
      setFailure(run.id, lines);
    } else {
      toast.value = lines;
    }
    await fetchRuns();
  } catch (err) {
    setFailure(run.id, [formatApiError(err, t('error.unknown'))]);
  } finally {
    undoingRunId.value = null;
  }
}

function openPurgeConfirm(): void {
  actionError.value = null;
  toast.value = null;
  confirmingPurge.value = true;
}

function purgeLines(report: PurgeReport): string[] {
  const lines = [
    report.purged_items > 0
      ? tp('history.purge.resultPurged', report.purged_items, {
          size: formatSize(report.freed_bytes),
        })
      : t('history.purge.resultNothing'),
  ];
  if (report.skipped_young > 0) {
    lines.push(tp('history.purge.resultSkippedYoung', report.skipped_young));
  }
  if (report.skipped_identity > 0) {
    lines.push(tp('history.purge.resultSkippedIdentity', report.skipped_identity));
  }
  return lines;
}

async function confirmPurge(): Promise<void> {
  if (purging.value) {
    return;
  }
  purging.value = true;
  try {
    const report = await purgeTrash();
    confirmingPurge.value = false;
    toast.value = purgeLines(report);
    await fetchRuns();
    // Nothing of the last clean left in the Trash means nothing left to undo.
    const last = runs.value.find((run) => run.id === flow.state.result?.run_id);
    if (last && !canUndoRun(last)) {
      flow.closeUndoBanner();
    }
  } catch (err) {
    confirmingPurge.value = false;
    actionError.value = formatApiError(err, t('error.unknown'));
  } finally {
    purging.value = false;
  }
}

// The Undo banner above this page can undo the last clean too.
watch(
  () => flow.state.undoReport,
  (report) => {
    if (report && undoingRunId.value === null) {
      void fetchRuns();
    }
  },
);

onMounted(() => {
  void fetchRuns();
});
</script>

<template>
  <div class="relative h-full min-h-0" data-view="history">
    <ToolbarActions>
      <Button
        :disabled="purging || inTrash.length === 0"
        data-action="empty-trash"
        @click="openPurgeConfirm"
      >
        <Icon name="trash" :size="14" />
        {{ t('history.purge.button') }}
      </Button>
    </ToolbarActions>

    <div class="flex h-full min-h-0 flex-col overflow-y-auto px-6 pt-4 pb-5">
      <div
        v-if="actionError"
        role="alert"
        class="mb-3 rounded-control border border-danger-line bg-danger-soft px-4 py-3 text-body text-danger"
      >
        {{ actionError }}
      </div>

      <StateBlock v-if="loading && runs.length === 0" kind="loading" :message="t('history.loading')" />

      <StateBlock
        v-else-if="loadError"
        kind="error"
        :title="t('history.errorTitle')"
        :message="loadError"
        :retry-label="t('history.retry')"
        @retry="fetchRuns"
      />

      <div v-else-if="runs.length === 0" class="kx-rise my-auto">
        <EmptyState icon="history" :title="t('history.emptyTitle')" :body="t('history.emptyBody')">
          <template #action>
            <RouterLink
              to="/"
              data-action="empty-scan-link"
              class="inline-flex h-7 items-center justify-center rounded-control bg-accent px-3 text-body font-medium text-accent-fg shadow-control transition-colors duration-fade hover:bg-accent-hover"
            >
              {{ t('history.emptyAction') }}
            </RouterLink>
          </template>
        </EmptyState>
      </div>

      <div v-else class="flex flex-col gap-3.5" data-part="history-list">
        <section
          v-for="(group, index) in groups"
          :key="group.section"
          class="kx-rise"
          :style="{ animationDelay: `${index * 40}ms` }"
          :aria-labelledby="`history-${group.section}`"
          :data-section="group.section"
        >
          <h2 :id="`history-${group.section}`" class="mx-1 mb-1.5 text-body font-semibold text-subtle">
            {{ t(`history.section.${group.section}`) }}
          </h2>
          <ul class="list-none rounded-card border border-line bg-surface">
            <HistoryRow
              v-for="run in group.runs"
              :key="run.id"
              :run="run"
              :undoing="undoingRunId === run.id"
              :locked="purging || (undoingRunId !== null && undoingRunId !== run.id)"
              :failure="undoFailures[run.id]"
              @undo="undo(run)"
              @dismiss-failure="setFailure(run.id, undefined)"
            />
          </ul>
        </section>
      </div>

      <div class="mt-auto flex shrink-0 justify-end pt-3">
        <RouterLink
          to="/advanced/runs"
          data-part="technical-details"
          class="text-caption text-muted transition-colors duration-fade hover:text-text hover:underline"
        >
          {{ t('history.technicalDetails') }}
        </RouterLink>
      </div>
    </div>

    <HistoryToast :lines="toast" @dismiss="toast = null" />

    <EmptyTrashSheet
      v-if="confirmingPurge"
      :busy="purging"
      @cancel="confirmingPurge = false"
      @confirm="confirmPurge"
    />
  </div>
</template>
