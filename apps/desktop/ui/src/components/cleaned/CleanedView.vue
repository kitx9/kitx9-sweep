<script setup lang="ts">
import { CircleCheck, RotateCcw, Trash2, TriangleAlert } from 'lucide-vue-next';
import { computed, onMounted, ref } from 'vue';
import { useRouter } from 'vue-router';
import { formatApiError } from '../../api/errors';
import { purgeTrash, undoRun, type PurgeReport } from '../../api/runs';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { t, tp } from '../../i18n';
import Button from '../ui/Button.vue';
import { formatSize } from '../../format';
import { humanizeSkippedTitle } from './wording';

const router = useRouter();
const flow = useCleanFlow();

const undoing = ref(false);

const confirmingEmpty = ref(false);
const purging = ref(false);
const purgeReport = ref<PurgeReport | null>(null);

const actionError = ref<string | null>(null);

const result = computed(() => flow.state.result);
// The report lives in the flow, so an Undo from the banner shows here too.
const undoReport = computed(() => flow.state.undoReport);
const busy = computed(() => undoing.value || purging.value);

onMounted(() => {
  if (!result.value) {
    void router.push('/');
  }
});

const movedSize = computed(() => formatSize(result.value?.moved_bytes ?? 0));

const freeNowBytes = computed(() => Math.max(0, result.value?.free_before ?? 0));
const freeAfterBytes = computed(() => {
  const r = result.value;
  if (!r) {
    return 0;
  }
  return Math.max(0, Math.max(r.free_after, r.free_before + r.moved_bytes));
});

const hasSpaceInfo = computed(() => {
  const r = result.value;
  return r !== null && (r.free_before > 0 || r.free_after > 0);
});

const freeNowSize = computed(() => formatSize(freeNowBytes.value));
const freeAfterSize = computed(() => formatSize(freeAfterBytes.value));

const diskBar = computed(() => {
  const r = result.value;
  const disk = flow.state.disk;
  if (!r || !disk || disk.total_bytes <= 0) {
    return null;
  }
  const total = disk.total_bytes;
  const usedExcludingTrash = Math.max(0, total - freeAfterBytes.value);
  const trash = Math.max(0, r.moved_bytes);
  const usedPct = Math.min(100, (usedExcludingTrash / total) * 100);
  const trashPct = Math.min(100 - usedPct, (trash / total) * 100);
  const usedSize = formatSize(usedExcludingTrash);
  return {
    usedPct,
    trashPct,
    usedSize,
    ariaLabel: t('cleaned.space.barLabel', {
      used: usedSize,
      trash: formatSize(trash),
      after: freeAfterSize.value,
    }),
  };
});

async function onUndo(): Promise<void> {
  const r = result.value;
  if (!r || busy.value) {
    return;
  }
  undoing.value = true;
  actionError.value = null;
  confirmingEmpty.value = false;
  try {
    flow.setUndoReport(await undoRun(r.run_id));
    flow.closeUndoBanner();
  } catch (err) {
    actionError.value = formatApiError(err, t('error.unknown'));
  } finally {
    undoing.value = false;
  }
}

function requestEmptyTrash(): void {
  if (busy.value) {
    return;
  }
  actionError.value = null;
  confirmingEmpty.value = true;
}

function cancelEmptyTrash(): void {
  if (purging.value) {
    return;
  }
  confirmingEmpty.value = false;
}

async function confirmEmptyTrash(): Promise<void> {
  if (purging.value) {
    return;
  }
  purging.value = true;
  actionError.value = null;
  try {
    purgeReport.value = await purgeTrash();
    // The items are gone from the Trash, so there is nothing left to undo.
    flow.closeUndoBanner();
    confirmingEmpty.value = false;
  } catch (err) {
    actionError.value = formatApiError(err, t('error.unknown'));
  } finally {
    purging.value = false;
  }
}

function onDone(): void {
  if (busy.value) {
    return;
  }
  flow.reset();
  void router.push('/');
}
</script>

<template>
  <div
    v-if="result"
    class="flex h-full min-h-0 flex-col items-center overflow-y-auto px-6 py-10"
    data-view="cleaned"
  >
    <div class="my-auto flex w-full max-w-[520px] flex-col items-center gap-7">
      <template v-if="undoReport">
        <RotateCcw
          class="size-16 text-ok-solid"
          :stroke-width="1.5"
          aria-hidden="true"
          data-part="restored-icon"
        />

        <div class="flex flex-col items-center gap-2 text-center" aria-live="polite" data-part="undo-result">
          <h1 class="m-0 text-[28px] leading-tight font-bold tracking-tight text-text" data-part="restored-title">
            {{ t('cleaned.undoResult.title') }}
          </h1>
          <p class="m-0 max-w-[460px] text-base leading-relaxed text-muted">
            {{
              undoReport.restored_count > 0
                ? tp('cleaned.undoResult.restored', undoReport.restored_count)
                : t('cleaned.undoResult.nothing')
            }}
          </p>
          <p v-if="undoReport.gone_count > 0" class="m-0 text-caption text-muted">
            {{ tp('cleaned.undoResult.gone', undoReport.gone_count) }}
          </p>
          <p v-if="undoReport.not_undoable_count > 0" class="m-0 text-caption text-muted">
            {{ tp('cleaned.undoResult.notUndoable', undoReport.not_undoable_count) }}
          </p>
          <p v-if="undoReport.skipped_count > 0" class="m-0 text-caption text-pending">
            {{ tp('cleaned.undoResult.leftInTrash', undoReport.skipped_count) }}
          </p>
          <p v-if="undoReport.failed_count > 0" class="m-0 text-caption text-danger">
            {{ tp('cleaned.undoResult.failed', undoReport.failed_count) }}
          </p>
        </div>

        <Button variant="primary" data-action="done" @click="onDone">
          {{ t('cleaned.undoResult.backHome') }}
        </Button>
      </template>

      <template v-else>
        <CircleCheck
          class="size-16 text-ok-solid"
          :stroke-width="1.5"
          aria-hidden="true"
          data-part="checkmark"
        />

        <div class="flex flex-col items-center gap-2 text-center">
          <h1
            class="m-0 text-[28px] leading-tight font-bold tracking-tight text-text tabular-nums"
            data-part="headline"
          >
            {{ t('cleaned.headline', { size: movedSize }) }}
          </h1>
          <p class="m-0 max-w-[460px] text-base leading-relaxed text-muted" data-part="subtitle">
            {{ t('cleaned.subtitle') }}
          </p>
          <p v-if="result.item_count > 0" class="m-0 text-caption text-subtle" data-part="item-count">
            {{ tp('cleaned.itemCount', result.item_count) }}
          </p>
        </div>

        <section
          v-if="hasSpaceInfo"
          class="flex w-full flex-col gap-2.5 rounded-card border border-line bg-surface p-card"
          data-part="space-card"
        >
          <div class="flex items-baseline justify-between gap-3 text-body">
            <span class="text-muted">{{ t('cleaned.space.title') }}</span>
            <strong class="font-semibold text-text tabular-nums" data-part="free-transition">
              {{ t('cleaned.space.transition', { before: freeNowSize, after: freeAfterSize }) }}
            </strong>
          </div>

          <div
            v-if="diskBar"
            role="img"
            :aria-label="diskBar.ariaLabel"
            class="flex h-2.5 w-full overflow-hidden rounded-full bg-fill-free"
            data-part="disk-bar"
          >
            <span
              class="h-full bg-fill-muted transition-[width] duration-200 ease-native"
              :style="{ width: `${diskBar.usedPct}%` }"
            />
            <span
              v-if="diskBar.trashPct > 0"
              class="h-full min-w-1 bg-ok-solid transition-[width] duration-200 ease-native"
              :style="{ width: `${diskBar.trashPct}%` }"
            />
          </div>

          <div class="flex flex-wrap gap-x-4 gap-y-1 text-caption text-muted tabular-nums">
            <span v-if="diskBar" data-part="space-used">
              {{ t('cleaned.space.used', { size: diskBar.usedSize }) }}
            </span>
            <span data-part="space-free-now">
              {{ t('cleaned.space.freeNow', { size: freeNowSize }) }}
            </span>
            <span data-part="space-in-trash">
              {{ t('cleaned.space.inTrash', { size: movedSize }) }}
            </span>
            <span data-part="space-free-after">
              {{ t('cleaned.space.freeAfter', { size: freeAfterSize }) }}
            </span>
          </div>
        </section>

        <section
          v-if="result.skipped.length > 0"
          class="w-full rounded-card border border-line bg-surface p-card"
          data-part="skipped"
        >
          <h2 class="m-0 text-body font-semibold text-text">
            {{ tp('cleaned.skipped.title', result.skipped.length) }}
          </h2>
          <ul class="mt-2 divide-y divide-line text-caption">
            <li
              v-for="item in result.skipped"
              :key="item.id"
              class="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-0.5 py-1.5 first:pt-0 last:pb-0"
              data-part="skipped-item"
            >
              <span class="font-medium text-text">{{ humanizeSkippedTitle(item.title, item.id) }}</span>
              <span class="text-muted">{{ item.reason }}</span>
            </li>
          </ul>
        </section>

        <div
          v-if="actionError"
          role="alert"
          class="w-full rounded-control border border-danger-line bg-danger-soft px-4 py-3 text-body text-danger"
          data-part="error"
        >
          {{ actionError }}
        </div>

        <section
          v-if="confirmingEmpty"
          class="flex w-full flex-col gap-3 rounded-card border border-danger-line bg-danger-soft p-card"
          data-part="empty-confirm"
        >
          <div class="flex items-start gap-2.5">
            <TriangleAlert
              class="mt-0.5 size-4 shrink-0 text-danger"
              :stroke-width="1.75"
              aria-hidden="true"
            />
            <div class="flex flex-col gap-1">
              <h2 class="m-0 text-body font-semibold text-danger">
                {{ t('cleaned.emptyConfirm.title') }}
              </h2>
              <p class="m-0 text-body text-text">
                {{ t('cleaned.emptyConfirm.body') }}
              </p>
            </div>
          </div>
          <div class="flex flex-wrap items-center justify-end gap-2">
            <Button
              variant="secondary"
              :disabled="purging"
              data-action="cancel-empty"
              @click="cancelEmptyTrash"
            >
              {{ t('cleaned.emptyConfirm.cancel') }}
            </Button>
            <Button
              variant="danger"
              :loading="purging"
              :disabled="purging"
              data-action="confirm-empty"
              @click="confirmEmptyTrash"
            >
              {{ purging ? t('cleaned.emptyConfirm.confirming') : t('cleaned.emptyConfirm.confirm') }}
            </Button>
          </div>
        </section>

        <section
          v-if="purgeReport"
          aria-live="polite"
          class="flex w-full flex-col gap-1 rounded-card border border-line bg-surface p-card"
          data-part="purge-result"
        >
          <h2 class="m-0 text-body font-semibold text-text">
            {{ t('cleaned.purgeResult.title') }}
          </h2>
          <p class="m-0 text-body text-text">
            {{
              purgeReport.purged_items > 0
                ? tp('cleaned.purgeResult.purged', purgeReport.purged_items, {
                    size: formatSize(purgeReport.freed_bytes),
                  })
                : t('cleaned.purgeResult.nothing')
            }}
          </p>
          <p v-if="purgeReport.skipped_young > 0" class="m-0 text-caption text-muted">
            {{ tp('cleaned.purgeResult.skippedYoung', purgeReport.skipped_young) }}
          </p>
          <p v-if="purgeReport.skipped_identity > 0" class="m-0 text-caption text-pending">
            {{ tp('cleaned.purgeResult.skippedIdentity', purgeReport.skipped_identity) }}
          </p>
        </section>

        <div class="flex flex-wrap items-center justify-center gap-3">
          <Button
            variant="primary"
            :loading="undoing"
            :disabled="busy"
            data-action="undo"
            @click="onUndo"
          >
            <RotateCcw v-if="!undoing" class="size-3.5" :stroke-width="1.75" aria-hidden="true" />
            {{ undoing ? t('cleaned.actions.undoing') : t('cleaned.actions.undo') }}
          </Button>
          <Button
            v-if="!confirmingEmpty && !purgeReport"
            variant="secondary"
            :disabled="busy"
            data-action="empty-trash"
            @click="requestEmptyTrash"
          >
            <Trash2 class="size-3.5" :stroke-width="1.75" aria-hidden="true" />
            {{ t('cleaned.actions.emptyTrash') }}
          </Button>
        </div>

        <p class="m-0 text-caption text-muted" data-part="undo-hint">{{ t('cleaned.undoHint') }}</p>

        <Button variant="ghost" :disabled="busy" data-action="done" @click="onDone">
          {{ t('cleaned.actions.done') }}
        </Button>
      </template>
    </div>
  </div>
</template>
