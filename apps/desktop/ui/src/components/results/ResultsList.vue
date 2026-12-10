<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import type { ConsumerItem } from '../../api/consumer';
import { detectedProjectFolders, getSettings } from '../../api/settings';
import { categoryIcon, Icon } from '../icons';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { t, tp } from '../../i18n';
import { formatEstimate } from '../../format';
import { groupItems, type ScanGroup } from '../scan/groups';
import { codeFolderCount, isProjectBuild } from './project';
import ResultRow from './ResultRow.vue';

interface ResultGroup extends Omit<ScanGroup, 'items'> {
  items: ConsumerItem[];
}

const { state, setIncluded } = useCleanFlow();

/**
 * Rows grouped by tool: Projects first, then the largest group first. The flow hands out its items
 * read-only; grouping only reads them, so the type is widened for the helper
 * and narrowed back to ConsumerItem for the rows.
 */
const groups = computed(() =>
  (groupItems(state.items as ConsumerItem[]) as ResultGroup[]).sort(
    (a, b) => Number(b.category === 'project_build') - Number(a.category === 'project_build'),
  ),
);

/** The code folders the scan looks in, for the Projects caption. */
const codeFolders = ref<string[]>([]);

onMounted(async () => {
  if (!state.items.some((item) => isProjectBuild(item as ConsumerItem))) return;
  try {
    // The saved project folders, or the detected ones while none are saved.
    const saved = (await getSettings()).project_roots ?? [];
    codeFolders.value = saved.length > 0 ? saved : await detectedProjectFolders();
  } catch {
    // The caption simply leaves the code folders out.
  }
});

function caption(group: ResultGroup): string {
  if (group.category !== 'project_build') return tp('scan.itemCount', group.items.length);
  const folders = tp('results.groups.projectsCaption', group.items.length);
  const roots = codeFolderCount(group.items, codeFolders.value);
  return roots === null
    ? folders
    : t('results.groups.projectsIn', { folders, roots: tp('results.groups.codeFolders', roots) });
}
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
        <Icon :name="categoryIcon(group.category)" class="shrink-0 text-muted" />
        <h2 class="text-body font-semibold text-text">
          {{ group.category === 'project_build' ? t('results.groups.projects') : t(`category.${group.category}`) }}
        </h2>
        <span class="text-caption text-muted" data-part="group-caption">{{ caption(group) }}</span>
        <span class="ml-auto text-caption text-muted">{{ formatEstimate(group.bytes) }}</span>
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
