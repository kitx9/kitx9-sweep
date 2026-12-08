<script setup lang="ts">
import { computed } from 'vue';
import { Code, Cog, FileText, Folder, Hammer, Package, type LucideIcon } from 'lucide-vue-next';
import type { ConsumerItem } from '../../api/consumer';
import type { Category } from '../../api/types.gen';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { t, tp } from '../../i18n';
import { formatDecimalBytes } from '../cleaned/format';
import { groupItems, type ScanGroup } from '../scan/groups';
import ResultRow from './ResultRow.vue';

interface ResultGroup extends Omit<ScanGroup, 'items'> {
  items: ConsumerItem[];
}

/** A line icon per tool category; the other categories get a folder. */
const ICON: Partial<Record<Category, LucideIcon>> = {
  xcode: Hammer,
  node: Package,
  rust: Cog,
  python: Code,
  logs: FileText,
};

const { state, setIncluded } = useCleanFlow();

/**
 * Rows grouped by tool, largest group first. The flow hands out its items
 * read-only; grouping only reads them, so the type is widened for the helper
 * and narrowed back to ConsumerItem for the rows.
 */
const groups = computed(() => groupItems(state.items as ConsumerItem[]) as ResultGroup[]);
</script>

<template>
  <!-- One row per item, grouped by tool. The box of each row is the item's
       place in the clean; locked items explain why they cannot be ticked. -->
  <div
    role="group"
    :aria-label="t('results.list.label')"
    class="divide-y divide-line overflow-hidden rounded-card border border-line bg-surface"
    data-part="results-list"
  >
    <section v-for="group in groups" :key="group.category" :data-group="group.category">
      <header class="flex items-center gap-2 bg-surface-2 px-card py-1.5">
        <component
          :is="ICON[group.category] ?? Folder"
          class="size-4 shrink-0 text-muted"
          :stroke-width="1.75"
          aria-hidden="true"
        />
        <h2 class="text-body font-semibold text-text">{{ t(`category.${group.category}`) }}</h2>
        <span class="text-caption text-muted">{{ tp('scan.itemCount', group.items.length) }}</span>
        <span class="ml-auto text-caption text-muted">~{{ formatDecimalBytes(group.bytes) }}</span>
      </header>
      <ul class="list-none">
        <ResultRow
          v-for="item in group.items"
          :key="item.id"
          :item="item"
          :included="state.included.has(item.id)"
          @toggle="setIncluded(item.id, $event)"
        />
      </ul>
    </section>
  </div>
</template>
