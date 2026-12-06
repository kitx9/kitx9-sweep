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
  type UndoReport,
} from '../api/runs';
import PurgeConfirmDialog from '../components/runs/PurgeConfirmDialog.vue';
import PurgeResultNotice from '../components/runs/PurgeResultNotice.vue';
import RunInspector from '../components/runs/RunInspector.vue';
import RunsSummaryStrip from '../components/runs/RunsSummaryStrip.vue';
import RunsTable from '../components/runs/RunsTable.vue';
import UndoConfirmDialog from '../components/runs/UndoConfirmDialog.vue';
import UndoResultNotice from '../components/runs/UndoResultNotice.vue';
import Button from '../components/ui/Button.vue';
import EmptyState from '../components/ui/EmptyState.vue';
import PageHeader from '../components/ui/PageHeader.vue';
import StateBlock from '../components/StateBlock.vue';
import { t } from '../i18n';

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

onMounted(() => {
  void fetchRuns();
});
</script>

<template>
  <div class="flex h-full min-h-0">
    <div class="flex min-w-0 flex-1 flex-col gap-6 overflow-y-auto p-page">
      <PageHeader :title="t('runs.title')" :subtitle="t('runs.subtitle')">
        <template #actions>
          <Button variant="secondary" :disabled="loading" @click="fetchRuns">
            {{ loading ? t('runs.refreshing') : t('runs.refresh') }}
          </Button>
          <Button variant="danger" :disabled="purging" @click="openPurgeDialog">
            {{ t('runs.purgeButton') }}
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

      <UndoResultNotice v-if="undoResult" :report="undoResult" @dismiss="undoResult = null" />
      <PurgeResultNotice v-if="purgeResult" :report="purgeResult" @dismiss="purgeResult = null" />

      <StateBlock v-if="loading && runs.length === 0" kind="loading" :message="t('runs.loading')" />
      <StateBlock
        v-else-if="loadError"
        kind="error"
        :title="t('runs.errorTitle')"
        :message="loadError"
        :retry-label="t('runs.retry')"
        @retry="fetchRuns"
      />
      <EmptyState v-else-if="runs.length === 0" :title="t('runs.empty')" />
      <template v-else>
        <RunsSummaryStrip :runs="runs" />
        <RunsTable :runs="runs" :active-id="activeRunId" @details="selectRun" @undo="openUndoDialog" />
      </template>
    </div>

    <Transition name="kx-inspector">
      <RunInspector
        v-if="detailOpen"
        :loading="detailLoading"
        :error="detailError"
        :detail="activeDetail"
        @close="closeDetail"
        @undo="openUndoDialog"
      />
    </Transition>

    <UndoConfirmDialog v-if="undoTarget" :run="undoTarget" :submitting="undoing" @cancel="cancelUndo" @confirm="confirmUndo" />
    <PurgeConfirmDialog v-if="purgeDialogOpen" :submitting="purging" @cancel="cancelPurge" @confirm="confirmPurge" />
  </div>
</template>
