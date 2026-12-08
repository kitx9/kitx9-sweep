<script setup lang="ts">
import { computed, ref } from 'vue';
import type { ConsumerItem } from '../../api/consumer';
import { useCleanFlow } from '../../composables/useCleanFlow';
import DetailsPane from '../scan/DetailsPane.vue';
import Treemap from '../scan/Treemap.vue';
import type { TreemapNode } from '../scan/treemap';
import { buildMapNodes, itemIdsFor } from './mapNodes';

const { state, setIncluded } = useCleanFlow();

const items = computed(() => state.items as ConsumerItem[]);
const nodes = computed(() => buildMapNodes(items.value, state.included));

/** The inspected block; the largest group until the user picks one. */
const pickedId = ref<string | null>(null);
const openId = ref<string | null>(null);

function find(list: TreemapNode[], id: string): TreemapNode | null {
  for (const node of list) {
    if (node.id === id) return node;
    const inside = find(node.children ?? [], id);
    if (inside) return inside;
  }
  return null;
}

const selected = computed(() => {
  const picked = pickedId.value === null ? null : find(nodes.value, pickedId.value);
  return picked ?? nodes.value[0] ?? null;
});

/** Ticking a group ticks every item in it that can be cleaned. */
function toggle(id: string, included: boolean): void {
  for (const itemId of itemIdsFor(id, items.value)) {
    setIncluded(itemId, included);
  }
}
</script>

<template>
  <div class="grid items-start gap-4 lg:grid-cols-[minmax(0,1fr)_280px]" data-part="results-map">
    <Treemap
      v-model:open-id="openId"
      :nodes="nodes"
      :selected-id="selected?.id ?? null"
      @inspect="pickedId = $event"
    />
    <DetailsPane :node="selected" @toggle="toggle" @open="openId = $event" />
  </div>
</template>
