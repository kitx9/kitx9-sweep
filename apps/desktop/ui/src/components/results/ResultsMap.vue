<script setup lang="ts">
import { computed, ref } from 'vue';
import type { ConsumerItem } from '../../api/consumer';
import { useCleanFlow } from '../../composables/useCleanFlow';
import DetailsPane from '../scan/DetailsPane.vue';
import Treemap from '../scan/Treemap.vue';
import type { TreemapNode } from '../scan/treemap';
import { buildMapNodes, itemIdsFor } from './mapNodes';

const { state, setIncluded, select } = useCleanFlow();

const items = computed(() => state.items as ConsumerItem[]);
const nodes = computed(() => buildMapNodes(items.value, state.included));

const hoveredId = ref<string | null>(null);
const openId = ref<string | null>(null);

function find(list: TreemapNode[], id: string | null): TreemapNode | null {
  for (const node of list) {
    if (node.id === id) return node;
    const inside = find(node.children ?? [], id);
    if (inside) return inside;
  }
  return null;
}

/** The selected tile or group, shared with the List; the largest item of the largest group without one. */
const selected = computed(
  () => find(nodes.value, state.selectedId) ?? nodes.value[0]?.children?.[0] ?? null,
);
/** The Details pane follows the pointer, and goes back to the selection when it leaves the map. */
const shown = computed(() => find(nodes.value, hoveredId.value) ?? selected.value);

/** Ticking a group ticks every item in it that can be cleaned. */
function toggle(id: string, included: boolean): void {
  for (const itemId of itemIdsFor(id, items.value)) {
    setIncluded(itemId, included);
  }
}
</script>

<template>
  <!-- The same split as the list: the map, and the Details pane beside it. -->
  <div class="flex min-h-0 min-w-0 flex-1" data-part="results-map">
    <Treemap
      v-model:open-id="openId"
      class="flex-1"
      :nodes="nodes"
      :selected-id="selected?.id ?? null"
      :leaving="state.departed"
      :returning="state.returned"
      @inspect="select($event)"
      @hover="hoveredId = $event"
    />
    <div class="w-inspector shrink-0 overflow-y-auto border-l border-line bg-bg" data-part="inspector">
      <DetailsPane :node="shown" @toggle="toggle" @open="openId = $event" />
    </div>
  </div>
</template>
