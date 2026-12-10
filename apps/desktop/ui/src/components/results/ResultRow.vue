<script setup lang="ts">
import { computed, useId } from 'vue';
import type { ConsumerItem } from '../../api/consumer';
import { isCheckFirst, isLeaving, isLocked, isReturning } from '../../composables/useCleanFlow';
import { formatEstimate, formatPath } from '../../format';
import { Icon, type IconName } from '../icons';
import RiskLabel from '../RiskLabel.vue';
import { leftOutReason, type LeftOutKind } from './leftOut';
import { rowName } from './listGroups';
import { lastUsedText, projectParts } from './project';

const props = defineProps<{
  item: ConsumerItem;
  included: boolean;
  /** The row the Details pane shows. */
  selected: boolean;
  /** The one row Tab lands on. */
  tabbable: boolean;
}>();

const emit = defineEmits<{ toggle: [included: boolean]; select: [] }>();

const nameId = useId();

/** An item the clean cannot take: its box is off and cannot be ticked. */
const locked = computed(() => isLocked(props.item));
const name = computed(() => rowName(props.item));
/**
 * Why the scan left the row out, shown instead of the path. A "Check first"
 * row already says so with its risk label; the Details pane explains it.
 */
const leftOut = computed(() => {
  const reason = leftOutReason(props.item, props.included);
  return reason?.kind === 'checkFirst' ? null : reason;
});
const REASON_ICON: Record<LeftOutKind, IconName> = { locked: 'lock', recent: 'clock', checkFirst: 'eye' };
/** The path (a project's folder), and when it was last used. */
const detail = computed(() => {
  const path = name.value.kind === null ? props.item.path : projectParts(props.item.path).folder;
  return [formatPath(path), lastUsedText(props.item)].filter(Boolean).join(' · ');
});
const dimmed = computed(() => locked.value || leftOut.value?.kind === 'recent');
const quiet = computed(() => (props.selected ? 'text-accent-fg/90' : 'text-subtle'));

function onToggle(): void {
  emit('select');
  emit('toggle', !props.included);
}
</script>

<template>
  <!-- 44 px, two lines. A click selects the row and shows its details; only
       the box puts it in the clean. Focus always selects, so the selection is
       the focus ring. -->
  <li
    :data-item-id="item.id"
    :data-locked="locked ? 'true' : undefined"
    :data-leaving="isLeaving(item.id) ? 'true' : undefined"
    :data-returning="isReturning(item.id) ? 'true' : undefined"
    :inert="isLeaving(item.id)"
    :aria-current="selected ? 'true' : undefined"
    :tabindex="tabbable ? 0 : -1"
    class="result-row relative mx-1.5 flex h-[44px] scroll-mt-[34px] items-center gap-[10px] rounded-control pr-2.5 pl-[26px] outline-none select-none"
    :class="selected ? 'bg-accent text-accent-fg' : 'text-text'"
    @click="emit('select')"
    @focus="emit('select')"
  >
    <!-- Arrows and Space work on the row, so the box is not a Tab stop. -->
    <input
      type="checkbox"
      tabindex="-1"
      :checked="included"
      :disabled="locked"
      :aria-labelledby="nameId"
      @click.stop
      @change="onToggle"
    />
    <div class="flex min-w-0 flex-1 flex-col">
      <div class="flex min-w-0 items-center gap-1.5">
        <span
          :id="nameId"
          class="truncate text-body"
          :class="!selected && dimmed ? 'text-subtle' : ''"
          :data-testid="name.kind === null ? 'name' : 'project-name'"
          >{{ name.name }}</span
        >
        <span
          v-if="name.kind !== null"
          class="shrink-0 rounded-[4px] px-[5px] font-mono text-[10.5px] leading-4"
          :class="selected ? 'bg-accent-fg/20 text-accent-fg' : 'bg-surface-3 text-muted'"
          data-testid="project-kind"
          >{{ name.kind }}</span
        >
      </div>
      <div class="flex min-w-0 items-center gap-[5px] text-caption whitespace-nowrap" :class="quiet">
        <template v-if="leftOut">
          <Icon :name="REASON_ICON[leftOut.kind]" :size="12" />
          <span class="truncate" :title="leftOut.text" data-testid="left-out" :data-reason="leftOut.kind">{{
            leftOut.text
          }}</span>
        </template>
        <template v-else>
          <RiskLabel
            :risk="item.risk"
            variant="inline"
            :selected="selected"
            :data-testid="isCheckFirst(item) ? 'check-first' : 'risk-label'"
          />
          <span class="opacity-60" aria-hidden="true">·</span>
          <span class="truncate" :title="detail" data-testid="path-line">{{ detail }}</span>
        </template>
      </div>
    </div>
    <span
      class="shrink-0 text-body whitespace-nowrap tabular-nums"
      :class="!selected && dimmed ? 'text-subtle' : ''"
      data-testid="size"
      >{{ formatEstimate(item.bytes_reclaimable) }}</span
    >
  </li>
</template>

<style scoped>
/* Moved to the Trash: the row slides out and the ones below close the gap. */
.result-row[data-leaving] {
  height: 0;
  overflow: hidden;
  opacity: 0;
  transform: translateX(-16px);
  transition:
    height var(--kx-duration-spring) var(--kx-spring),
    transform var(--kx-duration-spring) var(--kx-spring),
    opacity var(--kx-duration-spring) var(--kx-spring);
}

/* Put back by Undo: the row slides in and opens its gap again. */
.result-row[data-returning] {
  animation: row-return var(--kx-duration-spring) var(--kx-spring) backwards;
}
@keyframes row-return {
  from {
    height: 0;
    opacity: 0;
    transform: translateX(-16px);
  }
}

/* The hairline between rows starts under the text and gives way to the selection. */
.result-row::after {
  content: '';
  position: absolute;
  right: 6px;
  bottom: 0;
  left: 50px;
  height: 0.5px;
  background: var(--kx-line);
}
.result-row[aria-current='true']::after,
.result-row:has(+ .result-row[aria-current='true'])::after,
.result-row:last-child::after {
  opacity: 0;
}

/* On the accent fill the box turns white, with an accent mark. */
.result-row[aria-current='true'] input[type='checkbox'] {
  border-color: var(--kx-accent-fg);
  background-color: transparent;
}
.result-row[aria-current='true'] input[type='checkbox']:checked {
  background-color: var(--kx-accent-fg);
  background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 12 12'%3E%3Cpath d='M2.6 6.3 4.9 8.5 9.4 3.6' fill='none' stroke='%230066d6' stroke-width='1.9' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E");
}
</style>
