<script setup lang="ts">
// One clean in History: what it moved, who ran it and where the files are now,
// with Undo while they are in the Trash. Opens in place to its items.
import { computed, onMounted, ref, useId, watch } from 'vue';
import { getPlan } from '../../api/plans';
import { getRunDetail, type RunDetail, type RunSummary } from '../../api/runs';
import { formatSize, formatTime } from '../../format';
import { t, tp } from '../../i18n';
import { Icon, type IconName } from '../icons';
import RevealButton from '../reveal/RevealButton.vue';
import RiskLabel from '../RiskLabel.vue';
import Badge from '../ui/Badge.vue';
import Button from '../ui/Button.vue';
import type { BadgeTone } from '../ui/types';
import {
  approvalLabelKey,
  canUndoRun,
  formatRunTime,
  historyItems,
  movedBytesForEntries,
  movedBytesForRun,
  runState,
  type HistoryItem,
  type RunState,
} from './historyHelpers';

const props = defineProps<{
  run: RunSummary;
  /** This run's Undo is running. */
  undoing: boolean;
  /** Another Undo is running. */
  locked: boolean;
  /** What went wrong with the last Undo of this run, if anything. */
  failure?: string[];
}>();

const emit = defineEmits<{ undo: []; 'dismiss-failure': [] }>();

const LOOK: Record<RunState, { icon: IconName; circle: string; tone: BadgeTone }> = {
  inTrash: { icon: 'trash', circle: 'bg-pending-soft text-pending', tone: 'pending' },
  restored: { icon: 'undo', circle: 'bg-surface-3 text-muted', tone: 'neutral' },
  emptied: { icon: 'check', circle: 'bg-surface-3 text-muted', tone: 'neutral' },
  failed: { icon: 'warning', circle: 'bg-danger-soft text-danger', tone: 'danger' },
};

const state = computed(() => runState(props.run));
const look = computed(() => LOOK[state.value]);
const source = computed(() => approvalLabelKey(props.run.approved_by));

const open = ref(false);
const items = ref<HistoryItem[]>([]);
const itemsState = ref<'loading' | 'ready' | 'error'>('loading');
const detail = ref<RunDetail | null>(null);
const itemsId = useId();

// The summary stops counting what was restored or emptied; the entries of the
// run still hold the sizes.
const movedBytes = computed(
  () => movedBytesForRun(props.run) || (detail.value ? movedBytesForEntries(detail.value.entries) : 0),
);

const headline = computed(() => {
  if (movedBytes.value > 0) {
    return t('history.movedToTrash', { size: formatSize(movedBytes.value) });
  }
  return tp('history.cleanOfItems', props.run.items);
});

let request = 0;

async function loadDetail(): Promise<RunDetail> {
  const found = await getRunDetail(props.run.id);
  detail.value = found;
  return found;
}

async function loadItems(): Promise<void> {
  const mine = ++request;
  try {
    // The plan only adds names and risk labels: without it the items still list.
    const [found, plan] = await Promise.all([
      loadDetail(),
      getPlan(props.run.plan_hash).catch(() => null),
    ]);
    if (mine !== request) return;
    items.value = historyItems(found.entries, plan?.items ?? []);
    itemsState.value = 'ready';
  } catch {
    if (mine === request) itemsState.value = 'error';
  }
}

function toggle(): void {
  open.value = !open.value;
  if (open.value) {
    itemsState.value = 'loading';
    void loadItems();
  }
}

function loadSize(): void {
  if (movedBytesForRun(props.run) === 0) {
    // Without it the row says how many items it held, which is still true.
    void loadDetail().catch(() => undefined);
  }
}

onMounted(loadSize);

// Undo and Empty Trash move the files: read where they are again.
watch(
  () => `${props.run.pending_trash}:${props.run.undone}`,
  () => (open.value ? void loadItems() : loadSize()),
);
</script>

<template>
  <li class="history-row relative" data-part="history-row" :data-state="state">
    <div class="flex min-h-[54px] items-center gap-3 pr-3">
      <button
        type="button"
        class="flex min-w-0 flex-1 items-center gap-3 self-stretch rounded-control py-2 pl-2.5 text-left"
        :aria-expanded="open"
        :aria-controls="open ? itemsId : undefined"
        :title="t(open ? 'history.hideItems' : 'history.showItems')"
        data-action="toggle-items"
        @click="toggle"
      >
        <span class="grid w-[18px] shrink-0 place-items-center text-subtle">
          <Icon
            name="chevron-right"
            :size="12"
            class="transition-transform duration-snap ease-spring-snap"
            :class="open ? 'rotate-90' : ''"
          />
        </span>
        <span
          class="grid size-7 shrink-0 place-items-center rounded-full transition-colors duration-fade"
          :class="look.circle"
          aria-hidden="true"
        >
          <Icon :name="look.icon" :size="16" />
        </span>
        <span class="flex min-w-0 flex-col tabular-nums">
          <span class="truncate text-body text-text" data-part="moved-size">{{ headline }}</span>
          <span class="flex flex-wrap items-center gap-x-1 text-caption text-subtle">
            <span data-part="item-count">{{ tp('history.itemCount', run.items) }}</span>
            <template v-if="source">
              <span aria-hidden="true">·</span>
              <span data-part="approval-label">{{ t(source) }}</span>
            </template>
            <span aria-hidden="true">·</span>
            <time
              :datetime="new Date(run.started_at).toISOString()"
              :title="formatTime(run.started_at)"
              data-part="run-time"
            >
              {{ formatRunTime(run.started_at) }}
            </time>
          </span>
        </span>
      </button>

      <Transition name="history-status" mode="out-in">
        <Badge :key="state" :tone="look.tone" data-part="status">
          {{ t(`history.status.${state}`) }}
        </Badge>
      </Transition>

      <Button
        v-if="canUndoRun(run)"
        size="sm"
        :loading="undoing"
        :disabled="locked"
        data-action="undo"
        @click="emit('undo')"
      >
        <Icon v-if="!undoing" name="undo" :size="14" />
        {{ undoing ? t('history.undo.undoing') : t('history.undo.button') }}
      </Button>
    </div>

    <div
      v-if="failure"
      role="alert"
      class="mr-3 mb-2.5 ml-[52px] flex items-start justify-between gap-3 rounded-control bg-danger-soft px-3 py-2 text-caption text-danger"
      data-part="undo-failure"
    >
      <div>
        <p v-for="line in failure" :key="line">{{ line }}</p>
      </div>
      <Button variant="ghost" size="sm" data-action="dismiss-failure" @click="emit('dismiss-failure')">
        {{ t('history.undo.dismiss') }}
      </Button>
    </div>

    <Transition name="history-items">
      <div v-if="open" :id="itemsId" class="history-items grid" data-part="run-items">
        <div class="min-h-0 overflow-hidden">
          <p
            v-if="itemsState !== 'ready' || items.length === 0"
            class="border-t border-line py-2 pr-3 pl-[60px] text-caption"
            :class="itemsState === 'error' ? 'text-danger' : 'text-muted'"
          >
            {{
              t(
                itemsState === 'loading'
                  ? 'history.itemsLoading'
                  : itemsState === 'error'
                    ? 'history.itemsError'
                    : 'history.noItems',
              )
            }}
          </p>
          <ul v-else class="list-none">
            <li
              v-for="item in items"
              :key="item.itemId"
              class="flex min-h-8 items-center gap-3 border-t border-line pr-3 pl-[60px]"
              data-part="run-item"
            >
              <span class="min-w-0 truncate text-body text-text" data-part="item-title">{{ item.title }}</span>
              <RiskLabel :risk="item.risk" variant="inline" />
              <span class="ml-auto shrink-0 text-caption tabular-nums text-muted">
                {{ formatSize(item.bytes) }}
              </span>
              <!-- The button pins itself to the top of a flex row; the box centres it. -->
              <span class="flex shrink-0">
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
      </div>
    </Transition>
  </li>
</template>

<style scoped>
/* A hairline between rows that starts at the text, as grouped lists do. */
.history-row + .history-row::before {
  content: '';
  position: absolute;
  top: 0;
  right: 0;
  left: 52px;
  border-top: 1px solid var(--kx-line);
}

/* The items open by growing their grid row from nothing. */
.history-items {
  grid-template-rows: 1fr;
}
.history-items-enter-active,
.history-items-leave-active {
  transition:
    grid-template-rows var(--kx-duration-spring) var(--kx-spring),
    opacity var(--kx-duration-snap) var(--kx-ease);
}
.history-items-enter-from,
.history-items-leave-to {
  grid-template-rows: 0fr;
  opacity: 0;
}

/* The capsule crossfades when Undo or Empty Trash changes it. */
.history-status-enter-active,
.history-status-leave-active {
  transition: opacity var(--kx-duration-fade) var(--kx-ease);
}
.history-status-enter-from,
.history-status-leave-to {
  opacity: 0;
}
</style>
