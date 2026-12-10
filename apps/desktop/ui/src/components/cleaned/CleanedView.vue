<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRouter } from 'vue-router';
import { formatApiError } from '../../api/errors';
import { purgeTrash, undoRun, type PurgeReport } from '../../api/runs';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { useCountUp } from '../../composables/useCountUp';
import { useToolbarText } from '../../composables/useToolbar';
import { formatEstimate, formatSize } from '../../format';
import { t, tp } from '../../i18n';
import { categoryIcon, Icon } from '../icons';
import { itemTitle } from '../results/format';
import Button from '../ui/Button.vue';
import Sheet from '../ui/Sheet.vue';
import SuccessMark from '../ui/SuccessMark.vue';
import { humanizeSkippedTitle } from './wording';

const router = useRouter();
const flow = useCleanFlow();

const root = ref<HTMLElement | null>(null);
const undoing = ref(false);

const confirmingEmpty = ref(false);
const purging = ref(false);
const purgeReport = ref<PurgeReport | null>(null);

const actionError = ref<string | null>(null);
const showItems = ref(false);

const result = computed(() => flow.state.result);
// The report lives in the flow, so an Undo from the toast shows here too.
const undoReport = computed(() => flow.state.undoReport);
const busy = computed(() => undoing.value || purging.value);

useToolbarText(() => {
  const at = flow.state.cleanedAt;
  if (at === null) {
    return {};
  }
  const time = new Date(at);
  const two = (n: number) => String(n).padStart(2, '0');
  return {
    subtitle: t('cleaned.toolbarSubtitle', { time: `${two(time.getHours())}:${two(time.getMinutes())}` }),
  };
});

/** Done is the default button: it takes the focus, so Return presses it. */
async function focusDefault(): Promise<void> {
  await nextTick();
  root.value?.querySelector<HTMLElement>('[data-action="done"]')?.focus({ preventScroll: true });
}

/** Command-Z (Control-Z elsewhere) undoes the clean while this screen is open. */
function onKeydown(event: KeyboardEvent): void {
  const command = event.metaKey || event.ctrlKey;
  if (!command || event.shiftKey || event.altKey || event.key.toLowerCase() !== 'z') {
    return;
  }
  if (confirmingEmpty.value || undoReport.value || purgeReport.value) {
    return;
  }
  event.preventDefault();
  void onUndo();
}

onMounted(() => {
  if (!result.value) {
    void router.push('/');
    return;
  }
  countTarget.value = movedBytes.value;
  window.addEventListener('keydown', onKeydown);
  void focusDefault();
});

onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown));

// The buttons change with the screen's state: keep the default one focused.
watch(
  () => undoReport.value !== null,
  () => void focusDefault(),
);

const movedBytes = computed(() => result.value?.moved_bytes ?? 0);
const movedSize = computed(() => formatSize(movedBytes.value));
// The count starts at zero and runs once the screen is up.
const countTarget = ref(0);
const countedBytes = useCountUp(() => countTarget.value);
const headline = computed(() => t('cleaned.headline', { size: movedSize.value }));
const countingHeadline = computed(() =>
  t('cleaned.headline', { size: formatSize(Math.round(countedBytes.value)) }),
);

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

const diskName = computed(() => {
  const mount = flow.state.disk?.mount.trim();
  return mount && !mount.startsWith('/') ? mount : t('smartScan.disk.title');
});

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

/** What went to the Trash: the ticked items, without the ones the clean skipped. */
const movedItems = computed(() => {
  const skipped = new Set(result.value?.skipped.map((item) => item.id));
  return flow.selectedItems.value.filter((item) => !skipped.has(item.id));
});

async function onUndo(): Promise<void> {
  const r = result.value;
  if (!r || busy.value) {
    return;
  }
  undoing.value = true;
  actionError.value = null;
  try {
    flow.setUndoReport(await undoRun(r.run_id));
    flow.closeUndoOffer();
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
  actionError.value = null;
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
    flow.closeUndoOffer();
    confirmingEmpty.value = false;
    void focusDefault();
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
  flow.finish();
  void router.push('/');
}
</script>

<template>
  <div
    v-if="result"
    ref="root"
    class="flex h-full min-h-0 flex-col items-center overflow-y-auto px-10 pt-8 pb-6"
    data-view="cleaned"
  >
    <div class="my-auto flex w-full max-w-[520px] flex-col items-center text-center">
      <template v-if="undoReport">
        <span class="grid size-16 place-items-center rounded-full bg-ok-soft text-ok-solid">
          <Icon name="undo" :size="32" data-part="restored-icon" />
        </span>

        <div class="kx-rise mt-3 flex flex-col items-center gap-1.5" aria-live="polite" data-part="undo-result">
          <h1 class="m-0 text-figure font-bold tracking-[-0.02em] text-text" data-part="restored-title">
            {{ t('cleaned.undoResult.title') }}
          </h1>
          <p class="m-0 max-w-[440px] text-body text-muted">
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

        <Button variant="primary" class="mt-5 h-8! px-4!" data-action="done" @click="onDone">
          {{ t('cleaned.undoResult.backHome') }}
        </Button>
      </template>

      <template v-else>
        <SuccessMark class="mb-3" data-part="checkmark" />

        <!-- The size counts up on screen; screen readers get the final line. -->
        <h1
          class="m-0 text-figure font-bold tracking-[-0.02em] text-text tabular-nums"
          :aria-label="headline"
          data-part="headline"
        >
          {{ countingHeadline }}
        </h1>
        <p class="mt-1.5 mb-0 max-w-[440px] text-body text-muted" data-part="subtitle">
          {{ t('cleaned.subtitle') }}
        </p>

        <section
          v-if="hasSpaceInfo"
          class="kx-rise mt-[18px] flex w-full flex-col gap-2.5 rounded-card border border-line bg-surface px-3.5 py-3 text-left"
          data-part="space-card"
        >
          <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
            <span class="flex items-center gap-2 font-semibold text-text">
              <Icon name="hard-drive" class="text-subtle" />
              {{ diskName }}
            </span>
            <span class="text-muted tabular-nums" data-part="free-transition">
              {{ t('cleaned.space.available', { before: freeNowSize, after: freeAfterSize }) }}
            </span>
          </div>

          <div
            v-if="diskBar"
            role="img"
            :aria-label="diskBar.ariaLabel"
            class="flex h-2 w-full overflow-hidden rounded-full bg-surface-3"
            data-part="disk-bar"
          >
            <span class="h-full bg-fill-muted" :style="{ width: `${diskBar.usedPct}%` }" data-segment="used" />
            <span
              v-if="diskBar.trashPct > 0"
              class="kx-trash-segment h-full min-w-1"
              :style="{ width: `${diskBar.trashPct}%` }"
              data-segment="trash"
            />
          </div>

          <ul class="m-0 flex list-none flex-wrap gap-x-3.5 gap-y-1 p-0 text-caption text-muted tabular-nums">
            <li v-if="diskBar" class="flex items-center gap-1.5" data-part="space-used">
              <span class="size-2 rounded-[2px] bg-fill-muted" aria-hidden="true" />
              {{ t('cleaned.space.used', { size: diskBar.usedSize }) }}
            </li>
            <li class="flex items-center gap-1.5" data-part="space-in-trash">
              <span class="size-2 rounded-[2px] bg-pending-solid" aria-hidden="true" />
              {{ t('cleaned.space.inTrash', { size: movedSize }) }}
            </li>
            <li class="flex items-center gap-1.5" data-part="space-free-now">
              <span class="size-2 rounded-[2px] bg-surface-3" aria-hidden="true" />
              {{ t('cleaned.space.availableNow', { size: freeNowSize }) }}
            </li>
          </ul>
        </section>

        <div
          v-if="actionError && !confirmingEmpty"
          role="alert"
          class="mt-4 w-full rounded-control border border-danger-line bg-danger-soft px-4 py-3 text-left text-danger"
          data-part="error"
        >
          {{ actionError }}
        </div>

        <section
          v-if="purgeReport"
          aria-live="polite"
          class="mt-4 flex w-full flex-col gap-1 rounded-card border border-line bg-surface p-card text-left"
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

        <div class="mt-[18px] flex flex-wrap items-center justify-center gap-2">
          <Button
            variant="secondary"
            class="h-8! min-w-24 px-4!"
            :loading="undoing"
            :disabled="busy"
            data-action="undo"
            @click="onUndo"
          >
            <Icon v-if="!undoing" name="undo" :size="14" />
            {{ undoing ? t('cleaned.actions.undoing') : t('cleaned.actions.undo') }}
          </Button>
          <Button
            v-if="!purgeReport"
            variant="secondary"
            class="h-8! px-4!"
            :disabled="busy"
            data-action="empty-trash"
            @click="requestEmptyTrash"
          >
            <Icon name="trash" :size="14" />
            {{ t('cleaned.actions.emptyTrash') }}
          </Button>
          <Button
            variant="primary"
            class="h-8! min-w-24 px-4!"
            :disabled="busy"
            data-action="done"
            @click="onDone"
          >
            {{ t('cleaned.actions.done') }}
          </Button>
        </div>

        <template v-if="result.item_count > 0">
          <button
            v-if="movedItems.length > 0"
            type="button"
            class="mt-4 inline-flex items-center gap-1 rounded-control px-1.5 py-0.5 text-body text-muted hover:text-text"
            :aria-expanded="showItems"
            data-part="item-count"
            @click="showItems = !showItems"
          >
            <Icon
              name="chevron-right"
              :size="12"
              class="transition-transform duration-snap ease-spring-snap"
              :class="showItems ? 'rotate-90' : ''"
            />
            {{ tp('cleaned.itemCount', result.item_count) }}
          </button>
          <p v-else class="mt-4 mb-0 text-body text-muted" data-part="item-count">
            {{ tp('cleaned.itemCount', result.item_count) }}
          </p>
        </template>

        <Transition name="kx-collapse">
          <ul
            v-if="showItems"
            class="mt-2 mb-0 w-full shrink-0 list-none divide-y divide-line rounded-card border border-line bg-surface p-0 text-left"
            data-part="moved-items"
          >
            <li v-for="item in movedItems" :key="item.id" class="flex items-center gap-2 px-3 py-1.5">
              <Icon :name="categoryIcon(item.category)" :size="14" class="shrink-0 text-subtle" />
              <span class="min-w-0 flex-1 truncate text-text">{{ itemTitle(item) }}</span>
              <span class="shrink-0 text-muted tabular-nums">
                {{ formatEstimate(item.bytes_reclaimable, item.estimate) }}
              </span>
            </li>
          </ul>
        </Transition>

        <section
          v-if="result.skipped.length > 0"
          class="mt-4 w-full rounded-card border border-line bg-surface p-card text-left"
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
      </template>
    </div>

    <Sheet
      v-if="confirmingEmpty"
      :title="t('cleaned.emptyConfirm.title')"
      :dismissible="!purging"
      @close="cancelEmptyTrash"
    >
      <div data-part="empty-confirm">
        <p class="m-0 text-muted">{{ t('cleaned.emptyConfirm.body') }}</p>
        <p class="mt-2 mb-0 text-muted">{{ t('cleaned.emptyConfirm.window') }}</p>
        <p v-if="actionError" role="alert" class="mt-3 mb-0 text-danger" data-part="error">
          {{ actionError }}
        </p>
      </div>
      <template #actions>
        <Button variant="secondary" :disabled="purging" data-action="cancel-empty" @click="cancelEmptyTrash">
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
      </template>
    </Sheet>
  </div>
</template>

<style scoped>
/* The part of the disk that comes back when the Trash is emptied: striped. It
   shows as used space for a moment, then turns, so "before" and "after" read. */
.kx-trash-segment {
  position: relative;
  background: repeating-linear-gradient(
    135deg,
    var(--kx-pending-solid) 0 3px,
    color-mix(in srgb, var(--kx-pending-solid) 50%, var(--kx-surface)) 3px 6px
  );
}
.kx-trash-segment::after {
  content: '';
  position: absolute;
  inset: 0;
  background: var(--kx-fill-muted);
  opacity: 0;
  animation: kx-was-used 500ms var(--kx-ease) 300ms backwards;
}

@keyframes kx-was-used {
  from {
    opacity: 1;
  }
}

@media (prefers-reduced-motion: reduce) {
  .kx-trash-segment::after {
    animation: none !important;
  }
}
</style>
