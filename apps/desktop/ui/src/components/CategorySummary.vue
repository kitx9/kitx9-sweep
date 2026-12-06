<script setup lang="ts">
import { computed } from 'vue';
import type { Category, ItemView } from '../api/types.gen';
import { formatBytes, t } from '../i18n';

const props = defineProps<{
  items: ItemView[];
  selectedCategory: Category | 'all';
}>();

const emit = defineEmits<{
  selectCategory: [category: Category | 'all'];
}>();

interface CategoryBucket {
  category: Category;
  count: number;
  bytesReclaimable: number;
  estimate: boolean;
}

const buckets = computed<CategoryBucket[]>(() => {
  const map = new Map<Category, CategoryBucket>();
  for (const item of props.items) {
    const existing = map.get(item.category);
    if (existing) {
      existing.count += 1;
      existing.bytesReclaimable += item.bytes_reclaimable;
      existing.estimate = existing.estimate || item.estimate;
    } else {
      map.set(item.category, {
        category: item.category,
        count: 1,
        bytesReclaimable: item.bytes_reclaimable,
        estimate: item.estimate,
      });
    }
  }
  return Array.from(map.values()).sort((a, b) => b.bytesReclaimable - a.bytesReclaimable);
});

const totalReclaimable = computed(() =>
  props.items.reduce((sum, item) => sum + item.bytes_reclaimable, 0),
);
const totalEstimate = computed(() => props.items.some((item) => item.estimate));

function countLabel(count: number): string {
  return count === 1 ? t('scan.itemCountOne') : t('scan.itemCount', { count });
}

function toggleCategory(cat: Category) {
  emit('selectCategory', props.selectedCategory === cat ? 'all' : cat);
}
</script>

<template>
  <section class="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-5">
    <button
      type="button"
      class="flex flex-col rounded-lg border p-3 text-left transition"
      :class="
        selectedCategory === 'all'
          ? 'border-slate-900 bg-slate-900 text-white dark:border-slate-100 dark:bg-slate-100 dark:text-slate-950'
          : 'border-slate-200 bg-white hover:border-slate-300 dark:border-slate-800 dark:bg-slate-900 dark:hover:border-slate-700'
      "
      @click="emit('selectCategory', 'all')"
    >
      <span class="text-xs opacity-75">{{ t('scan.totalReclaimable') }}</span>
      <span class="mt-1 text-lg font-semibold tabular-nums">
        {{ totalEstimate ? '~' : '' }}{{ formatBytes(totalReclaimable) }}
      </span>
      <span class="mt-0.5 text-xs opacity-70">{{ countLabel(items.length) }}</span>
    </button>

    <button
      v-for="bucket in buckets"
      :key="bucket.category"
      type="button"
      class="flex flex-col rounded-lg border p-3 text-left transition"
      :class="
        selectedCategory === bucket.category
          ? 'border-blue-600 bg-blue-50 text-blue-950 dark:border-blue-400 dark:bg-blue-950/50 dark:text-blue-100'
          : 'border-slate-200 bg-white hover:border-slate-300 dark:border-slate-800 dark:bg-slate-900 dark:hover:border-slate-700'
      "
      @click="toggleCategory(bucket.category)"
    >
      <span class="truncate text-xs text-slate-600 dark:text-slate-400">
        {{ t(`category.${bucket.category}`) }}
      </span>
      <span class="mt-1 text-base font-semibold tabular-nums">
        {{ bucket.estimate ? '~' : '' }}{{ formatBytes(bucket.bytesReclaimable) }}
      </span>
      <span class="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
        {{ countLabel(bucket.count) }}
      </span>
    </button>
  </section>
</template>
