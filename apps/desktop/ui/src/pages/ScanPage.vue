<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { useRouter } from 'vue-router';
import { formatApiError } from '../api/errors';
import { createPlan } from '../api/plans';
import { explain, scan } from '../api/scan';
import type { Category, ExplainView, ItemView, Risk } from '../api/types.gen';
import CategorySummary from '../components/CategorySummary.vue';
import ExplainPanel from '../components/ExplainPanel.vue';
import RiskBadge from '../components/RiskBadge.vue';
import { formatBytes, t } from '../i18n';

type SortKey = 'path' | 'category' | 'risk' | 'size';
type SortDir = 'asc' | 'desc';

const RISK_ORDER: Record<Risk, number> = {
  regenerable: 0,
  redownload: 1,
  'user-data': 2,
  protected: 3,
};

const router = useRouter();

const items = ref<ItemView[]>([]);
const loading = ref(false);
const scanError = ref<string | null>(null);
const planError = ref<string | null>(null);
const creatingPlan = ref(false);

const selectedIds = ref<Set<string>>(new Set());
const searchQuery = ref('');
const categoryFilter = ref<Category | 'all'>('all');
const riskFilter = ref<Risk | 'all'>('all');
const sortKey = ref<SortKey>('size');
const sortDir = ref<SortDir>('desc');

const explainOpen = ref(false);
const explainLoading = ref(false);
const explainError = ref<string | null>(null);
const explanation = ref<ExplainView | null>(null);
const activeExplainId = ref<string | null>(null);

// Protected items are never shown in the Scan view.
const visibleItems = computed(() => items.value.filter((item) => item.risk !== 'protected'));

const availableCategories = computed<Category[]>(() => {
  const unique = new Set<Category>();
  for (const item of visibleItems.value) {
    unique.add(item.category);
  }
  return Array.from(unique).sort();
});

const filteredItems = computed(() => {
  const query = searchQuery.value.trim().toLowerCase();
  const filtered = visibleItems.value.filter((item) => {
    if (categoryFilter.value !== 'all' && item.category !== categoryFilter.value) {
      return false;
    }
    if (riskFilter.value !== 'all' && item.risk !== riskFilter.value) {
      return false;
    }
    if (!query) {
      return true;
    }
    return (
      item.path.toLowerCase().includes(query) ||
      item.rule.toLowerCase().includes(query) ||
      item.reason.toLowerCase().includes(query) ||
      (item.cost?.toLowerCase().includes(query) ?? false)
    );
  });

  const dir = sortDir.value === 'asc' ? 1 : -1;
  return [...filtered].sort((a, b) => {
    switch (sortKey.value) {
      case 'path':
        return a.path.localeCompare(b.path) * dir;
      case 'category':
        return a.category.localeCompare(b.category) * dir;
      case 'risk':
        return (RISK_ORDER[a.risk] - RISK_ORDER[b.risk]) * dir;
      case 'size':
        return (a.bytes_reclaimable - b.bytes_reclaimable) * dir;
    }
  });
});

const selectedItems = computed(() =>
  visibleItems.value.filter((item) => selectedIds.value.has(item.id)),
);
const selectedBytes = computed(() =>
  selectedItems.value.reduce((sum, item) => sum + item.bytes_reclaimable, 0),
);
const hasEstimate = computed(() => visibleItems.value.some((item) => item.estimate));

function isSelectable(item: ItemView): boolean {
  return (
    item.risk !== 'protected' && item.held_by.length === 0 && !item.contains_protected
  );
}

function toggleSelect(item: ItemView) {
  if (!isSelectable(item)) {
    return;
  }
  const next = new Set(selectedIds.value);
  if (next.has(item.id)) {
    next.delete(item.id);
  } else {
    next.add(item.id);
  }
  selectedIds.value = next;
}

function toggleSort(key: SortKey) {
  if (sortKey.value === key) {
    sortDir.value = sortDir.value === 'asc' ? 'desc' : 'asc';
  } else {
    sortKey.value = key;
    sortDir.value = key === 'size' ? 'desc' : 'asc';
  }
}

function sortIndicator(key: SortKey): string {
  if (sortKey.value !== key) {
    return '';
  }
  return sortDir.value === 'asc' ? ' ↑' : ' ↓';
}

function itemName(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

async function runScan() {
  loading.value = true;
  scanError.value = null;
  planError.value = null;
  try {
    const result = await scan();
    const safeItems = result.items.filter((item) => item.risk !== 'protected');
    items.value = safeItems;
    // User-data is never preselected; held items cannot be selected.
    const initial = new Set<string>();
    for (const item of safeItems) {
      if (item.selected && item.risk !== 'user-data' && item.held_by.length === 0) {
        initial.add(item.id);
      }
    }
    selectedIds.value = initial;
  } catch (err) {
    scanError.value = formatApiError(err, t('error.unknown'));
  } finally {
    loading.value = false;
  }
}

async function inspectItem(item: ItemView) {
  explainOpen.value = true;
  explainLoading.value = true;
  explainError.value = null;
  activeExplainId.value = item.id;
  try {
    explanation.value = await explain(item.id);
  } catch (err) {
    explanation.value = null;
    explainError.value = formatApiError(err, t('error.unknown'));
  } finally {
    explainLoading.value = false;
  }
}

function closeExplain() {
  explainOpen.value = false;
  activeExplainId.value = null;
}

async function handleCreatePlan() {
  const ids = Array.from(selectedIds.value);
  if (ids.length === 0 || creatingPlan.value) {
    return;
  }
  creatingPlan.value = true;
  planError.value = null;
  try {
    const plan = await createPlan(ids);
    await router.push({ name: 'plan', query: { hash: plan.plan_hash } });
  } catch (err) {
    planError.value = formatApiError(err, t('error.unknown'));
  } finally {
    creatingPlan.value = false;
  }
}

onMounted(() => {
  void runScan();
});
</script>

<template>
  <div class="flex h-full min-h-0">
    <div class="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto p-6">
      <header class="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h1 class="text-xl font-semibold text-slate-900 dark:text-slate-100">
            {{ t('scan.title') }}
          </h1>
          <p class="mt-1 text-sm text-slate-600 dark:text-slate-400">
            {{ t('scan.subtitle') }}
          </p>
        </div>
        <div class="flex items-center gap-2">
          <button
            type="button"
            class="rounded-md border border-slate-300 bg-white px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:bg-slate-800"
            :disabled="loading"
            @click="runScan"
          >
            {{ loading ? t('scan.scanning') : t('scan.rescan') }}
          </button>
          <button
            type="button"
            class="rounded-md bg-blue-600 px-3.5 py-1.5 text-sm font-medium text-white hover:bg-blue-700 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-blue-500 dark:hover:bg-blue-400"
            :disabled="loading || creatingPlan || selectedIds.size === 0"
            @click="handleCreatePlan"
          >
            {{
              creatingPlan
                ? t('scan.creatingPlan')
                : t('scan.createPlan', { count: selectedIds.size })
            }}
          </button>
        </div>
      </header>

      <div
        v-if="planError"
        role="alert"
        class="rounded-md border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-800 dark:border-rose-900 dark:bg-rose-950/50 dark:text-rose-200"
      >
        {{ planError }}
      </div>

      <div
        v-if="loading && visibleItems.length === 0"
        class="flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-slate-300 py-16 text-sm text-slate-500 dark:border-slate-700 dark:text-slate-400"
      >
        {{ t('scan.loading') }}
      </div>

      <div
        v-else-if="scanError"
        role="alert"
        class="flex flex-col items-start gap-3 rounded-lg border border-rose-200 bg-rose-50 p-5 dark:border-rose-900 dark:bg-rose-950/50"
      >
        <div class="text-sm font-semibold text-rose-900 dark:text-rose-100">
          {{ t('scan.errorTitle') }}
        </div>
        <p class="text-sm text-rose-800 dark:text-rose-200">{{ scanError }}</p>
        <button
          type="button"
          class="rounded-md bg-rose-700 px-3 py-1.5 text-xs font-medium text-white hover:bg-rose-800 dark:bg-rose-600 dark:hover:bg-rose-500"
          @click="runScan"
        >
          {{ t('scan.retry') }}
        </button>
      </div>

      <div
        v-else-if="visibleItems.length === 0"
        class="flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-slate-300 py-16 text-sm text-slate-500 dark:border-slate-700 dark:text-slate-400"
      >
        {{ t('scan.empty') }}
      </div>

      <template v-else>
        <CategorySummary
          :items="visibleItems"
          :selected-category="categoryFilter"
          @select-category="categoryFilter = $event"
        />

        <div class="flex flex-wrap items-center justify-between gap-3">
          <div class="flex flex-1 flex-wrap items-center gap-2">
            <input
              v-model="searchQuery"
              type="search"
              :placeholder="t('scan.searchPlaceholder')"
              class="w-64 rounded-md border border-slate-300 bg-white px-3 py-1.5 text-sm text-slate-900 placeholder:text-slate-400 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100"
            />
            <select
              v-model="categoryFilter"
              aria-label="Filter by category"
              class="rounded-md border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-800 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100"
            >
              <option value="all">{{ t('scan.allCategories') }}</option>
              <option v-for="cat in availableCategories" :key="cat" :value="cat">
                {{ t(`category.${cat}`) }}
              </option>
            </select>
            <select
              v-model="riskFilter"
              aria-label="Filter by risk"
              class="rounded-md border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-800 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100"
            >
              <option value="all">{{ t('scan.allRisks') }}</option>
              <option value="regenerable">{{ t('risk.regenerable') }}</option>
              <option value="redownload">{{ t('risk.redownload') }}</option>
              <option value="user-data">{{ t('risk.user-data') }}</option>
            </select>
          </div>
          <div class="text-xs text-slate-600 tabular-nums dark:text-slate-400">
            {{
              t('scan.selectedSummary', {
                count: selectedIds.size,
                size: formatBytes(selectedBytes),
              })
            }}
          </div>
        </div>

        <div
          v-if="filteredItems.length === 0"
          class="rounded-lg border border-dashed border-slate-300 py-12 text-center text-sm text-slate-500 dark:border-slate-700 dark:text-slate-400"
        >
          {{ t('scan.emptyFiltered') }}
        </div>

        <div
          v-else
          class="overflow-x-auto rounded-lg border border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-900"
        >
          <table class="w-full border-collapse text-left text-sm">
            <thead class="border-b border-slate-200 bg-slate-50 text-xs font-medium text-slate-600 dark:border-slate-800 dark:bg-slate-800/60 dark:text-slate-300">
              <tr>
                <th class="w-10 px-3 py-2.5">{{ t('scan.columns.select') }}</th>
                <th class="px-3 py-2.5">
                  <button type="button" class="hover:underline" @click="toggleSort('path')">
                    {{ t('scan.columns.path') }}{{ sortIndicator('path') }}
                  </button>
                </th>
                <th class="px-3 py-2.5">
                  <button type="button" class="hover:underline" @click="toggleSort('category')">
                    {{ t('scan.columns.category') }}{{ sortIndicator('category') }}
                  </button>
                </th>
                <th class="px-3 py-2.5">
                  <button type="button" class="hover:underline" @click="toggleSort('risk')">
                    {{ t('scan.columns.risk') }}{{ sortIndicator('risk') }}
                  </button>
                </th>
                <th class="px-3 py-2.5 text-right">
                  <button type="button" class="hover:underline" @click="toggleSort('size')">
                    {{ t('scan.columns.size') }}{{ sortIndicator('size') }}
                  </button>
                </th>
                <th class="px-3 py-2.5">{{ t('scan.columns.reason') }}</th>
                <th class="w-20 px-3 py-2.5" />
              </tr>
            </thead>
            <tbody class="divide-y divide-slate-200 dark:divide-slate-800">
              <tr
                v-for="item in filteredItems"
                :key="item.id"
                class="transition hover:bg-slate-50 dark:hover:bg-slate-800/40"
                :class="
                  activeExplainId === item.id ? 'bg-blue-50/70 dark:bg-blue-950/30' : ''
                "
              >
                <td class="px-3 py-2.5 align-top">
                  <input
                    type="checkbox"
                    :checked="selectedIds.has(item.id)"
                    :disabled="!isSelectable(item)"
                    :aria-label="`Select ${item.path}`"
                    class="mt-1 h-4 w-4 rounded border-slate-300 text-blue-600 disabled:opacity-40"
                    @change="toggleSelect(item)"
                  />
                </td>
                <td class="max-w-xs px-3 py-2.5 align-top">
                  <div class="truncate font-medium text-slate-900 dark:text-slate-100">
                    {{ itemName(item.path) }}
                  </div>
                  <div class="truncate font-mono text-xs text-slate-500 dark:text-slate-400" :title="item.path">
                    {{ item.path }}
                  </div>
                  <div
                    v-if="item.contains_protected"
                    class="mt-1 text-xs text-amber-700 dark:text-amber-300"
                  >
                    {{ t('scan.containsProtected') }}
                  </div>
                  <div
                    v-if="item.held_by.length > 0"
                    class="mt-1 text-xs text-amber-700 dark:text-amber-300"
                  >
                    {{
                      t('scan.heldBy', {
                        processes: item.held_by.map((p) => `${p.name} (${p.pid})`).join(', '),
                      })
                    }}
                  </div>
                </td>
                <td class="whitespace-nowrap px-3 py-2.5 align-top text-xs text-slate-700 dark:text-slate-300">
                  {{ t(`category.${item.category}`) }}
                </td>
                <td class="whitespace-nowrap px-3 py-2.5 align-top">
                  <RiskBadge :risk="item.risk" />
                </td>
                <td class="whitespace-nowrap px-3 py-2.5 text-right align-top font-mono text-xs font-medium tabular-nums text-slate-900 dark:text-slate-100">
                  {{ item.estimate ? '~' : '' }}{{ formatBytes(item.bytes_reclaimable) }}
                </td>
                <td class="max-w-sm px-3 py-2.5 align-top text-xs">
                  <div class="text-slate-800 dark:text-slate-200">{{ item.reason }}</div>
                  <div v-if="item.cost" class="mt-0.5 text-slate-500 dark:text-slate-400">
                    {{ item.cost }}
                  </div>
                </td>
                <td class="px-3 py-2.5 text-right align-top">
                  <button
                    type="button"
                    class="rounded border border-slate-200 px-2 py-1 text-xs text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
                    @click="inspectItem(item)"
                  >
                    {{ t('scan.explainButton') }}
                  </button>
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <footer class="flex flex-col gap-1 text-xs text-slate-500 dark:text-slate-400">
          <p v-if="hasEstimate">{{ t('scan.estimateNote') }}</p>
          <p>{{ t('scan.userDataNote') }}</p>
        </footer>
      </template>
    </div>

    <ExplainPanel
      v-if="explainOpen"
      :loading="explainLoading"
      :error="explainError"
      :explanation="explanation"
      @close="closeExplain"
    />
  </div>
</template>
