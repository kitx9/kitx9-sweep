<script setup lang="ts">
import { computed, ref, watchEffect } from 'vue';
import { ChevronRight } from 'lucide-vue-next';
import { t, tp } from '../../i18n';
import { formatEstimate } from '../../format';
import { isLocked, type ScanGroup } from './groups';
import ScanRow from './ScanRow.vue';

const props = defineProps<{
  group: ScanGroup;
  totalBytes: number;
  expanded: boolean;
  selectedIds: Set<string>;
  activeId: string | null;
}>();
const emit = defineEmits<{
  'toggle-expanded': [];
  'toggle-group': [];
  'toggle-item': [id: string];
  explain: [id: string];
}>();

const plannable = computed(() => props.group.items.filter((item) => !isLocked(item)));
const selectedCount = computed(
  () => plannable.value.filter((item) => props.selectedIds.has(item.id)).length,
);
const allSelected = computed(
  () => plannable.value.length > 0 && selectedCount.value === plannable.value.length,
);
const someSelected = computed(() => selectedCount.value > 0 && !allSelected.value);
const share = computed(() =>
  props.totalBytes > 0 ? Math.min(100, (props.group.bytes / props.totalBytes) * 100) : 0,
);

const box = ref<HTMLInputElement | null>(null);
watchEffect(() => {
  if (box.value) {
    box.value.indeterminate = someSelected.value;
  }
});

const bodyId = `scan-group-${props.group.category}`;
const name = computed(() => t(`category.${props.group.category}`));
</script>

<template>
  <section class="overflow-hidden rounded-card border border-line bg-surface" :data-group="group.category">
    <div class="flex items-center gap-3 px-4 py-3">
      <input
        ref="box"
        type="checkbox"
        :checked="allSelected"
        :disabled="plannable.length === 0"
        :aria-label="t('scan.selectGroup', { name })"
        data-testid="group-checkbox"
        @change="emit('toggle-group')"
      />
      <button
        type="button"
        class="flex min-w-0 flex-1 items-center gap-3 rounded-control text-left outline-none focus-visible:ring-2 focus-visible:ring-accent"
        :aria-expanded="expanded"
        :aria-controls="bodyId"
        data-testid="group-toggle"
        @click="emit('toggle-expanded')"
      >
        <ChevronRight
          class="size-4 shrink-0 text-muted transition-transform duration-200 ease-native"
          :class="expanded ? 'rotate-90' : ''"
          :stroke-width="1.75"
          aria-hidden="true"
        />
        <span class="text-body font-medium text-text">{{ name }}</span>
        <span class="text-caption tabular-nums text-muted">{{
            tp('scan.itemCount', group.items.length)
          }}</span>
        <span class="ml-auto text-body font-medium tabular-nums text-text">
          {{ formatEstimate(group.bytes, group.estimate) }}
        </span>
      </button>
    </div>
    <div
      class="mx-4 mb-3 h-1 overflow-hidden rounded-full bg-surface-2"
      role="img"
      :aria-label="t('scan.groupShare', { percent: Math.round(share) })"
    >
      <div class="h-full rounded-full bg-accent" :style="{ width: `${share}%` }" />
    </div>
    <Transition name="kx-collapse">
      <ul v-show="expanded" :id="bodyId" class="list-none">
        <ScanRow
          v-for="item in group.items"
          :key="item.id"
          :item="item"
          :selected="selectedIds.has(item.id)"
          :active="activeId === item.id"
          @toggle="emit('toggle-item', item.id)"
          @explain="emit('explain', item.id)"
        />
      </ul>
    </Transition>
  </section>
</template>
