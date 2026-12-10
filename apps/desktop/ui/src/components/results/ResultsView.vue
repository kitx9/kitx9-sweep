<script setup lang="ts">
import { computed, ref } from 'vue';
import { useRouter } from 'vue-router';
import { LayoutPanelLeft, List, LoaderCircle } from 'lucide-vue-next';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { useToolbarText } from '../../composables/useToolbar';
import { t } from '../../i18n';
import { formatSize } from '../../format';
import ToolbarActions from '../shell/ToolbarActions.vue';
import Button from '../ui/Button.vue';
import EmptyState from '../ui/EmptyState.vue';
import SegmentedControl from '../ui/SegmentedControl.vue';
import type { SegmentedOption } from '../ui/types';
import CleanBar from './CleanBar.vue';
import CleanConfirmSheet from './CleanConfirmSheet.vue';
import ResultsList from './ResultsList.vue';

type View = 'map' | 'list';

const view = ref<View>('list');
const options = computed<SegmentedOption<View>[]>(() => [
  { value: 'list', label: t('results.view.list'), icon: List },
  { value: 'map', label: t('results.view.map'), icon: LayoutPanelLeft },
]);

const { state, selectedItems, needsCheckFirstConfirm, cleanSelectedItems } = useCleanFlow();
const router = useRouter();
const confirmOpen = ref(false);
const cleanError = ref<string | null>(null);
const cleaning = computed(() => state.phase === 'cleaning');

const items = computed(() => state.items);
const title = computed(() =>
  t('results.title', { size: formatSize(items.value.reduce((sum, item) => sum + item.bytes_reclaimable, 0)) }),
);
useToolbarText(() => (items.value.length > 0 ? { title: title.value } : {}));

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
  <!-- The header and the found items scroll; the Clean bar stays at the bottom. -->
  <div class="relative flex h-full min-h-0 flex-col" data-page="results">
    <div class="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <template v-if="items.length > 0">
        <!-- The toolbar carries the found size and the List/Map switch. -->
        <ToolbarActions>
          <SegmentedControl v-model="view" :options="options" :label="t('results.view.label')" />
        </ToolbarActions>
        <p class="shrink-0 p-page pb-4 text-body text-muted" data-part="intro">{{ t('results.subtitle') }}</p>
        <div class="shrink-0 px-page pb-page">
          <ResultsList v-if="view === 'list'" />
          <!-- The space map is passed in by the page: a treemap with its details pane. -->
          <slot v-else name="map" />
        </div>
      </template>
      <EmptyState v-else :title="t('scan.empty')" class="flex-1">
        <template #action>
          <Button variant="secondary" @click="router.push('/')">{{ t('results.emptyAction') }}</Button>
        </template>
      </EmptyState>
    </div>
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
      <LoaderCircle class="size-8 animate-spin text-accent motion-reduce:animate-none" :stroke-width="1.5" aria-hidden="true" />
      <p class="text-section font-semibold text-text">{{ t('results.cleaning') }}</p>
    </div>
  </div>
</template>
