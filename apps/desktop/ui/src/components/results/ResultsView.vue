<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { useRouter } from 'vue-router';
import type { ConsumerItem } from '../../api/consumer';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { useToolbarText } from '../../composables/useToolbar';
import { t } from '../../i18n';
import { formatSize } from '../../format';
import { Icon } from '../icons';
import DetailsPane from '../scan/DetailsPane.vue';
import ToolbarActions from '../shell/ToolbarActions.vue';
import Button from '../ui/Button.vue';
import EmptyState from '../ui/EmptyState.vue';
import SegmentedControl from '../ui/SegmentedControl.vue';
import type { SegmentedOption } from '../ui/types';
import CleanBar from './CleanBar.vue';
import CleanConfirmSheet from './CleanConfirmSheet.vue';
import type { SortKey } from './listGroups';
import { itemNode } from './mapNodes';
import ResultsList from './ResultsList.vue';
import SortMenu from './SortMenu.vue';

type View = 'map' | 'list';

const view = ref<View>('list');
const options = computed<SegmentedOption<View>[]>(() => [
  { value: 'list', label: t('results.view.list'), icon: 'list' },
  { value: 'map', label: t('results.view.map'), icon: 'treemap' },
]);

const query = ref('');
const sort = ref<SortKey>('size');
const searchField = ref<HTMLInputElement | null>(null);
const list = ref<InstanceType<typeof ResultsList> | null>(null);
/** The row of the list the Details pane shows. */
const selectedId = ref<string | null>(null);

const { state, selectedItems, needsCheckFirstConfirm, setIncluded, cleanSelectedItems } = useCleanFlow();
const router = useRouter();
const confirmOpen = ref(false);
const cleanError = ref<string | null>(null);
const cleaning = computed(() => state.phase === 'cleaning');

const items = computed(() => state.items);
const found = computed(() => items.value.reduce((sum, item) => sum + item.bytes_reclaimable, 0));
useToolbarText(() =>
  items.value.length > 0
    ? { title: t('results.toolbarTitle'), subtitle: t('results.toolbarFound', { size: formatSize(found.value) }) }
    : {},
);

const inspected = computed(() => {
  const item = state.items.find((i) => i.id === selectedId.value);
  return item ? itemNode(item as ConsumerItem, state.included) : null;
});

// Search is part of the list, so typing in it from the map goes back there.
function onSearch(event: Event): void {
  query.value = (event.target as HTMLInputElement).value;
  view.value = 'list';
}

function onSearchKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape') {
    event.preventDefault();
    query.value = '';
    searchField.value?.blur();
  } else if (event.key === 'ArrowDown' || event.key === 'Enter') {
    event.preventDefault();
    searchField.value?.blur();
    list.value?.move(1);
  }
}

// Cmd+F searches; Cmd+1 and Cmd+2 switch between List and Map.
function onShortcut(event: KeyboardEvent): void {
  if (!(event.metaKey || event.ctrlKey) || event.altKey || event.shiftKey) return;
  if (items.value.length === 0 || document.querySelector('[aria-modal="true"]')) return;
  const key = event.key.toLowerCase();
  if (key === 'f') {
    searchField.value?.focus();
    searchField.value?.select();
  } else if (key === '1' || key === '2') {
    view.value = key === '1' ? 'list' : 'map';
  } else {
    return;
  }
  event.preventDefault();
}

onMounted(() => window.addEventListener('keydown', onShortcut));
onBeforeUnmount(() => window.removeEventListener('keydown', onShortcut));

/** Runs the clean and opens the Cleaned screen; a failure stays here, selection kept. */
async function runClean(confirmedCheckFirst: boolean): Promise<void> {
  if (cleaning.value) return;
  confirmOpen.value = false;
  cleanError.value = null;
  const failure = await cleanSelectedItems(confirmedCheckFirst);
  if (failure) {
    cleanError.value = failure;
    return;
  }
  await router.push('/cleaned');
}

/** Safe items go to the Trash at once. Only "Check first" items ask once. */
function onClean(): void {
  if (needsCheckFirstConfirm.value) {
    confirmOpen.value = true;
  } else {
    void runClean(false);
  }
}
</script>

<template>
  <!-- The list and its Details pane (or the map) fill the window; the Clean bar
       stays at the bottom. -->
  <div class="relative flex h-full min-h-0 flex-col" data-page="results">
    <template v-if="items.length > 0">
      <!-- The toolbar carries the found size, Search, Sort, List/Map and Rescan. -->
      <ToolbarActions>
        <label
          class="flex h-7 w-[150px] items-center gap-[5px] rounded-[7px] bg-surface-3 px-2 text-subtle focus-within:ring-2 focus-within:ring-focus"
        >
          <Icon name="search" :size="14" />
          <input
            ref="searchField"
            type="search"
            class="w-full min-w-0 cursor-text bg-transparent text-xs text-text outline-none placeholder:text-subtle"
            :value="query"
            :placeholder="t('results.search.placeholder')"
            :aria-label="t('results.search.label')"
            data-part="search"
            @input="onSearch"
            @keydown="onSearchKeydown"
          />
        </label>
        <SortMenu v-model="sort" />
        <SegmentedControl v-model="view" :options="options" :label="t('results.view.label')" />
        <button
          type="button"
          class="grid size-7 place-items-center rounded-control text-muted hover:bg-sidebar-hover disabled:opacity-50"
          :aria-label="t('results.rescan')"
          :title="t('results.rescan')"
          :disabled="cleaning"
          data-action="rescan"
          @click="router.push('/scanning')"
        >
          <Icon name="rescan" :size="16" />
        </button>
      </ToolbarActions>
      <div v-if="view === 'list'" class="flex min-h-0 flex-1">
        <ResultsList
          ref="list"
          v-model:selected-id="selectedId"
          :query="query"
          :sort="sort"
          class="min-h-0 min-w-0 flex-1 overflow-y-auto"
          @clear-query="query = ''"
        />
        <div class="w-inspector shrink-0 overflow-y-auto border-l border-line p-3" data-part="inspector">
          <DetailsPane :node="inspected" @toggle="setIncluded" />
        </div>
      </div>
      <!-- The space map is passed in by the page: a treemap with its details pane. -->
      <div v-else class="min-h-0 flex-1 overflow-y-auto p-page">
        <slot name="map" />
      </div>
    </template>
    <EmptyState v-else :title="t('scan.empty')" class="flex-1">
      <template #action>
        <Button variant="secondary" @click="router.push('/')">{{ t('results.emptyAction') }}</Button>
      </template>
    </EmptyState>
    <p
      v-if="cleanError"
      role="alert"
      class="mx-page mb-2 shrink-0 rounded-control bg-danger-soft px-3 py-2 text-danger"
      data-testid="clean-error"
    >
      {{ cleanError }}
    </p>
    <CleanBar v-if="items.length > 0" :busy="cleaning" @clean="onClean" />
    <CleanConfirmSheet
      v-if="confirmOpen"
      :items="selectedItems"
      @cancel="confirmOpen = false"
      @confirm="runClean(true)"
    />
    <!-- The Cleaning state: the clean runs at once, so this is all there is to wait on. -->
    <div
      v-if="cleaning"
      class="absolute inset-0 z-10 flex flex-col items-center justify-center gap-3 bg-bg/85"
      role="status"
      aria-live="polite"
      data-part="cleaning"
    >
      <Icon name="spinner" :size="32" spin class="text-accent" />
      <p class="text-section font-semibold text-text">{{ t('results.cleaning') }}</p>
    </div>
  </div>
</template>
