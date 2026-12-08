<script setup lang="ts">
import { computed, ref } from 'vue';
import { useRouter } from 'vue-router';
import { LayoutPanelLeft, List } from 'lucide-vue-next';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { t } from '../../i18n';
import { formatDecimalBytes } from '../cleaned/format';
import Button from '../ui/Button.vue';
import EmptyState from '../ui/EmptyState.vue';
import SegmentedControl from '../ui/SegmentedControl.vue';
import type { SegmentedOption } from '../ui/types';
import CleanBar from './CleanBar.vue';
import CleanConfirmSheet from './CleanConfirmSheet.vue';
import ResultsList from './ResultsList.vue';

type View = 'map' | 'list';

const view = ref<View>('map');
const options = computed<SegmentedOption<View>[]>(() => [
  { value: 'map', label: t('results.view.map'), icon: LayoutPanelLeft },
  { value: 'list', label: t('results.view.list'), icon: List },
]);

const { state, selectedItems } = useCleanFlow();
const router = useRouter();
const confirmOpen = ref(false);

const items = computed(() => state.items);
const title = computed(() =>
  t('results.title', { size: formatDecimalBytes(items.value.reduce((sum, item) => sum + item.bytes_reclaimable, 0)) }),
);
</script>

<template>
  <!-- The header and the found items scroll; the Clean bar stays at the bottom. -->
  <div class="flex h-full min-h-0 flex-col" data-page="results">
    <div class="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <template v-if="items.length > 0">
        <div class="flex shrink-0 flex-wrap items-end gap-4 p-page">
          <div class="flex min-w-0 flex-1 basis-80 flex-col gap-1.5">
            <h1 class="text-title font-semibold tracking-tight text-text">{{ title }}</h1>
            <p class="text-body text-muted">{{ t('results.subtitle') }}</p>
          </div>
          <SegmentedControl v-model="view" :options="options" :label="t('results.view.label')" />
        </div>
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
    <CleanBar v-if="items.length > 0" @clean="confirmOpen = true" />
    <CleanConfirmSheet
      v-if="confirmOpen"
      :items="selectedItems"
      @cancel="confirmOpen = false"
      @done="confirmOpen = false"
    />
  </div>
</template>
