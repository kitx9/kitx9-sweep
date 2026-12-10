<script setup lang="ts">
import { computed, useId } from 'vue';
import { isLocked } from '../../composables/useCleanFlow';
import { formatEstimate } from '../../format';
import { t, tp } from '../../i18n';
import { categoryIcon, Icon } from '../icons';
import { groupTitle, type ListGroup } from './listGroups';
import { codeFolderCount } from './project';
import ResultRow from './ResultRow.vue';
import type { Category } from '../../api/types.gen';

const props = defineProps<{
  group: ListGroup;
  included: ReadonlySet<string>;
  selectedId: string | null;
  tabbableId: string | null;
  collapsed: boolean;
  /** The code folders the scan looks in, for the Projects caption. */
  codeFolders: readonly string[];
}>();

const emit = defineEmits<{
  'toggle-collapsed': [];
  /** Rows to put in, or take out of, the clean. */
  include: [ids: string[], included: boolean];
  select: [id: string];
}>();

const bodyId = useId();
const title = computed(() => groupTitle(props.group.category));

const caption = computed(() => {
  const { category, items } = props.group;
  if (category !== 'project_build') return tp('scan.itemCount', items.length);
  const folders = tp('results.groups.projectsCaption', items.length);
  const roots = codeFolderCount(items, props.codeFolders);
  return roots === null
    ? folders
    : t('results.groups.projectsIn', { folders, roots: tp('results.groups.codeFolders', roots) });
});

/** The rows the group's box acts on: locked ones never join the clean. */
const tickable = computed(() => props.group.items.filter((item) => !isLocked(item)).map((item) => item.id));
const ticked = computed(() => tickable.value.filter((id) => props.included.has(id)).length);
const all = computed(() => ticked.value > 0 && ticked.value === tickable.value.length);
const some = computed(() => ticked.value > 0 && !all.value);

/** The colour of the group's icon: the same series as its blocks on the map. */
const COLOR: Partial<Record<Category, string>> = {
  project_build: 'var(--kx-map-indigo)',
  xcode: 'var(--kx-map-blue)',
  node: 'var(--kx-map-green)',
  rust: 'var(--kx-map-orange)',
  python: 'var(--kx-map-teal)',
};
const color = computed(() => COLOR[props.group.category] ?? 'var(--kx-map-gray)');
</script>

<template>
  <section :data-group="group.category">
    <!-- Stays at the top of the list while its rows scroll under it. -->
    <header
      class="sticky top-0 z-[2] flex h-[30px] items-center gap-[7px] border-b border-line bg-surface-2/90 pr-4 pl-1.5 backdrop-blur-md select-none"
    >
      <button
        type="button"
        class="grid size-[18px] shrink-0 place-items-center rounded-[4px] text-subtle hover:bg-surface-3"
        :aria-expanded="!collapsed"
        :aria-controls="bodyId"
        :aria-label="t('results.groups.toggle', { name: title })"
        data-part="disclosure"
        @click="emit('toggle-collapsed')"
      >
        <Icon
          name="chevron-down"
          :size="12"
          class="transition-transform duration-spring ease-spring"
          :class="collapsed ? '-rotate-90' : ''"
        />
      </button>
      <input
        type="checkbox"
        :checked="all"
        :indeterminate="some"
        :disabled="tickable.length === 0"
        :aria-label="t('results.groups.include', { name: title })"
        data-part="group-box"
        @change="emit('include', tickable, !all)"
      />
      <span class="flex shrink-0" :style="{ color }"><Icon :name="categoryIcon(group.category)" :size="14" /></span>
      <h2 class="shrink-0 text-body font-semibold text-text">{{ title }}</h2>
      <span class="truncate text-caption text-muted" data-part="group-caption">{{ caption }}</span>
      <span class="ml-auto shrink-0 text-caption font-semibold text-muted tabular-nums" data-part="group-total">
        {{ formatEstimate(group.bytes) }}
      </span>
    </header>
    <!-- Folds by its grid row, so the rows below follow it up. -->
    <div
      :id="bodyId"
      class="grid transition-[grid-template-rows] duration-spring ease-spring"
      :class="collapsed ? 'grid-rows-[0fr]' : 'grid-rows-[1fr]'"
    >
      <div class="min-h-0 overflow-hidden" :inert="collapsed" :data-collapsed="collapsed ? 'true' : undefined">
        <TransitionGroup tag="ul" name="kx-row" class="relative list-none py-[3px]">
          <ResultRow
            v-for="item in group.items"
            :key="item.id"
            :item="item"
            :included="included.has(item.id)"
            :selected="selectedId === item.id"
            :tabbable="tabbableId === item.id"
            @toggle="emit('include', [item.id], $event)"
            @select="emit('select', item.id)"
          />
        </TransitionGroup>
      </div>
    </div>
  </section>
</template>
