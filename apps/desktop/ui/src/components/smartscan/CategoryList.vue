<script setup lang="ts">
// What Smart Scan looks at, as one grouped list. Before a scan each row says
// what the last one found there; during a scan the rows tick off in place.
import { useId } from 'vue';
import { formatEstimate } from '../../format';
import { t } from '../../i18n';
import { Icon, type IconName } from '../icons';
import type { CategoryRow, ScanPlaceKey } from './categories';

defineProps<{
  /** The heading above the list. */
  title: string;
  rows: readonly CategoryRow[];
}>();

const headingId = useId();

const ICONS: Record<ScanPlaceKey, IconName> = {
  caches: 'package',
  builds: 'hammer',
  projects: 'folder-code',
  logs: 'logs',
  other: 'folder',
};

function size(row: CategoryRow): string {
  return formatEstimate(row.bytes ?? 0, row.estimate ?? false);
}

function status(row: CategoryRow): string {
  switch (row.state) {
    case 'waiting':
      return t('smartScan.list.waiting');
    case 'scanning':
      return t('smartScan.list.scanning');
    case 'done':
      return row.bytes ? size(row) : t('smartScan.list.nothing');
    default:
      if (row.bytes === null) return '';
      return row.bytes > 0
        ? t('smartScan.list.lastTime', { size: size(row) })
        : t('smartScan.list.nothingLastTime');
  }
}
</script>

<template>
  <section :aria-labelledby="headingId" data-part="categories">
    <h2 :id="headingId" class="mx-1 mb-1.5 text-body font-semibold text-text">{{ title }}</h2>
    <ul class="list-none overflow-hidden rounded-card border border-line bg-surface">
      <li
        v-for="row in rows"
        :key="row.key"
        class="row relative flex min-h-[46px] items-center gap-[11px] px-3.5 py-1.5"
        :data-category="row.key"
        :data-state="row.state"
      >
        <Icon :name="ICONS[row.key]" class="shrink-0 text-accent" />
        <span class="flex min-w-0 flex-1 flex-col">
          <span class="truncate text-body text-text">{{ t(`smartScan.categories.${row.key}`) }}</span>
          <span class="truncate text-caption text-subtle" :title="t(`smartScan.categories.${row.key}Hint`)">
            {{ t(`smartScan.categories.${row.key}Hint`) }}
          </span>
        </span>
        <span
          class="flex shrink-0 items-center gap-1.5 text-[12px] whitespace-nowrap tabular-nums"
          :class="row.state === 'done' ? 'text-text' : 'text-subtle'"
          data-part="category-status"
        >
          <Icon v-if="row.state === 'scanning'" name="spinner" :size="14" spin />
          <template v-else-if="row.state === 'done'">
            <Icon name="check" :size="14" class="check text-ok" />
            <span class="sr-only">{{ t('smartScan.list.done') }}</span>
          </template>
          {{ status(row) }}
        </span>
      </li>
    </ul>
  </section>
</template>

<style scoped>
/* Hairlines start where the text does, as in a grouped Mac list. */
.row + .row::before {
  content: '';
  position: absolute;
  top: 0;
  right: 0;
  left: 41px;
  height: 1px;
  background: var(--kx-line);
}

.check {
  animation: pop var(--kx-duration-snap) var(--kx-spring-snap) backwards;
}
@keyframes pop {
  from {
    opacity: 0;
    transform: scale(0.6);
  }
}
</style>
