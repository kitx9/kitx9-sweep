<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { useRouter } from 'vue-router';
import { formatApiError } from '../api/errors';
import { createPlan } from '../api/plans';
import { explain, scan } from '../api/scan';
import type { Category, ExplainView, ItemView, Risk } from '../api/types.gen';
import CategorySummary from '../components/CategorySummary.vue';
import ExplainPanel from '../components/ExplainPanel.vue';
import StateBlock from '../components/StateBlock.vue';
import RiskBadge from '../components/RiskBadge.vue';
import { formatPath } from '../format';
import { formatBytes, t } from '../i18n';

type SortKey = 'path' | 'category' | 'risk' | 'size';
type SortDir = 'asc' | 'desc';

const RISK_ORDER: Record<Risk, number> = {
  regenerable: 0,
  redownload: 1,
  'user_data': 2,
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

// The engine decides which items a selection could plan; the rest are
// locked so a ticked item never drops out of the plan unseen.
function isSelectable(item: ItemView): boolean {
  return item.plannable;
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
    // User-data is never preselected; items the engine would not plan
    // cannot be selected.
    const initial = new Set<string>();
    for (const item of safeItems) {
      if (item.selected && item.risk !== 'user_data' && isSelectable(item)) {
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
          <h1 class="text-xl font-semibold text-text">
            {{ t('scan.title') }}
          </h1>
          <p class="mt-1 text-sm text-muted">
            {{ t('scan.subtitle') }}
          </p>
        </div>
        <div class="flex items-center gap-2">
          <button
            type="button"
            class="rounded-md border border-line-strong bg-surface px-3 py-1.5 text-sm font-medium text-muted hover:bg-surface-2 disabled:opacity-50"
            :disabled="loading"
            @click="runScan"
          >
            {{ loading ? t('scan.scanning') : t('scan.rescan') }}
          </button>
          <button
            type="button"
            class="rounded-md bg-accent px-3.5 py-1.5 text-sm font-medium text-accent-fg hover:bg-accent-hover disabled:cursor-not-allowed disabled:opacity-50"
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
        class="rounded-md border border-danger-line bg-danger-soft px-4 py-3 text-sm text-danger"
      >
        {{ planError }}
      </div>

      <StateBlock v-if="loading && visibleItems.length === 0" kind="loading" :message="t('scan.loading')" />

      <StateBlock
  v-else-if="scanError"
  kind="error"
  :title="t('scan.errorTitle')"
  :message="scanError"
  :retry-label="t('scan.retry')"
  @retry="runScan"
/>

      <StateBlock v-else-if="visibleItems.length === 0" kind="empty" :message="t('scan.empty')" />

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
              class="w-64 rounded-md border border-line-strong bg-surface px-3 py-1.5 text-sm text-text placeholder:text-subtle focus:border-accent focus:outline-none"
            />
            <select
              v-model="categoryFilter"
              :aria-label="t('scan.filterByCategory')"
              class="rounded-md border border-line-strong bg-surface px-2.5 py-1.5 text-sm text-text"
            >
              <option value="all">{{ t('scan.allCategories') }}</option>
              <option v-for="cat in availableCategories" :key="cat" :value="cat">
                {{ t(`category.${cat}`) }}
              </option>
            </select>
            <select
              v-model="riskFilter"
              :aria-label="t('scan.filterByRisk')"
              class="rounded-md border border-line-strong bg-surface px-2.5 py-1.5 text-sm text-text"
            >
              <option value="all">{{ t('scan.allRisks') }}</option>
              <option value="regenerable">{{ t('risk.regenerable') }}</option>
              <option value="redownload">{{ t('risk.redownload') }}</option>
              <option value="user_data">{{ t('risk.user_data') }}</option>
            </select>
          </div>
          <div class="text-xs text-muted tabular-nums">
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
          class="rounded-lg border border-dashed border-line-strong py-12 text-center text-sm text-subtle"
        >
          {{ t('scan.emptyFiltered') }}
        </div>

        <div
          v-else
          class="overflow-x-auto rounded-lg border border-line bg-surface"
        >
          <table class="w-full border-collapse text-left text-sm">
            <thead class="border-b border-line bg-surface-2 text-xs font-medium text-muted">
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
            <tbody class="divide-y divide-line">
              <tr
                v-for="item in filteredItems"
                :key="item.id"
                class="transition hover:bg-surface-2"
                :class="
                  activeExplainId === item.id ? 'bg-accent-soft' : ''
                "
              >
                <td class="px-3 py-2.5 align-top">
                  <input
                    type="checkbox"
                    :checked="selectedIds.has(item.id)"
                    :disabled="!isSelectable(item)"
                    :aria-label="t('scan.selectItem', { path: item.path })"
                    class="mt-1 h-4 w-4 rounded border-line-strong text-accent disabled:opacity-40"
                    @change="toggleSelect(item)"
                  />
                </td>
                <td class="max-w-xs px-3 py-2.5 align-top">
                  <div class="truncate font-medium text-text">
                    {{ itemName(item.path) }}
                  </div>
                  <div class="truncate font-mono text-xs text-subtle" :title="item.path">
                    {{ formatPath(item.path) }}
                  </div>
                  <div
                    v-if="item.contains_protected"
                    class="mt-1 text-xs text-muted"
                  >
                    {{ t('scan.containsProtected') }}
                  </div>
                  <div
                    v-if="item.held_by.length > 0"
                    class="mt-1 text-xs text-muted"
                  >
                    {{
                      t('scan.heldBy', {
                        processes: item.held_by.map((p) => `${p.name} (${p.pid})`).join(', '),
                      })
                    }}
                  </div>
                  <div
                    v-else-if="item.exclusion && !item.contains_protected"
                    class="mt-1 text-xs text-muted"
                    data-testid="scan-exclusion"
                  >
                    {{ item.exclusion.message }}
                  </div>
                </td>
                <td class="whitespace-nowrap px-3 py-2.5 align-top text-xs text-muted">
                  {{ t(`category.${item.category}`) }}
                </td>
                <td class="whitespace-nowrap px-3 py-2.5 align-top">
                  <RiskBadge :risk="item.risk" />
                </td>
                <td class="whitespace-nowrap px-3 py-2.5 text-right align-top font-mono text-xs font-medium tabular-nums text-text">
                  {{ item.estimate ? '~' : '' }}{{ formatBytes(item.bytes_reclaimable) }}
                </td>
                <td class="max-w-sm px-3 py-2.5 align-top text-xs">
                  <div class="text-text">{{ item.reason }}</div>
                  <div v-if="item.cost" class="mt-0.5 text-subtle">
                    {{ item.cost }}
                  </div>
                </td>
                <td class="px-3 py-2.5 text-right align-top">
                  <button
                    type="button"
                    class="rounded border border-line px-2 py-1 text-xs whitespace-nowrap text-muted hover:bg-surface-2"
                    @click="inspectItem(item)"
                  >
                    {{ t('scan.explainButton') }}
                  </button>
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <footer class="flex flex-col gap-1 text-xs text-subtle">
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
