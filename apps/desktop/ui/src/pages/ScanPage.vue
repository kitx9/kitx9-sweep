<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { useRouter } from 'vue-router';
import { formatApiError } from '../api/errors';
import { createPlan } from '../api/plans';
import { explain, scan } from '../api/scan';
import type { ExplainView, ItemView, Risk } from '../api/types.gen';
import ExplainPanel from '../components/ExplainPanel.vue';
import ScanGroupSection from '../components/scan/ScanGroupSection.vue';
import ScanToolbar from '../components/scan/ScanToolbar.vue';
import { groupItems, isLocked } from '../components/scan/groups';
import StateBlock from '../components/StateBlock.vue';
import Button from '../components/ui/Button.vue';
import PageHeader from '../components/ui/PageHeader.vue';
import { t } from '../i18n';
import { formatEstimate } from '../format';

const router = useRouter();

const items = ref<ItemView[]>([]);
const loading = ref(false);
const scanError = ref<string | null>(null);
const planError = ref<string | null>(null);
const creatingPlan = ref(false);

const selectedIds = ref<Set<string>>(new Set());
const collapsed = ref<Set<string>>(new Set());
const searchQuery = ref('');
const riskFilter = ref<Risk | 'all'>('all');

const explainOpen = ref(false);
const explainLoading = ref(false);
const explainError = ref<string | null>(null);
const explanation = ref<ExplainView | null>(null);
const activeExplainId = ref<string | null>(null);

// Protected items are never shown in the Scan view.
const visibleItems = computed(() => items.value.filter((item) => item.risk !== 'protected'));

const filteredItems = computed(() => {
  const query = searchQuery.value.trim().toLowerCase();
  return visibleItems.value.filter((item) => {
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
});

const groups = computed(() => groupItems(filteredItems.value));
// A group's bar is its share of everything found, so it stays put while filtering.
const totalBytes = computed(() =>
  visibleItems.value.reduce((sum, item) => sum + item.bytes_reclaimable, 0),
);
const totalEstimate = computed(() => visibleItems.value.some((item) => item.estimate));

const selectedItems = computed(() =>
  visibleItems.value.filter((item) => selectedIds.value.has(item.id)),
);
const selectedBytes = computed(() =>
  selectedItems.value.reduce((sum, item) => sum + item.bytes_reclaimable, 0),
);
const selectedEstimate = computed(() => selectedItems.value.some((item) => item.estimate));

function sizeText(bytes: number, estimate: boolean): string {
  return formatEstimate(bytes, estimate);
}

function toggleItem(id: string) {
  const item = visibleItems.value.find((candidate) => candidate.id === id);
  if (!item || isLocked(item)) {
    return;
  }
  const next = new Set(selectedIds.value);
  if (next.has(id)) {
    next.delete(id);
  } else {
    next.add(id);
  }
  selectedIds.value = next;
}

// Selects or clears only the plannable items of a group; locked ones never change.
function toggleGroup(category: string) {
  const group = groups.value.find((candidate) => candidate.category === category);
  if (!group) {
    return;
  }
  const plannable = group.items.filter((item) => !isLocked(item));
  const next = new Set(selectedIds.value);
  if (plannable.every((item) => next.has(item.id))) {
    for (const item of plannable) {
      next.delete(item.id);
    }
  } else {
    for (const item of plannable) {
      next.add(item.id);
    }
  }
  selectedIds.value = next;
}

function toggleExpanded(category: string) {
  const next = new Set(collapsed.value);
  if (next.has(category)) {
    next.delete(category);
  } else {
    next.add(category);
  }
  collapsed.value = next;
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
      if (item.selected && item.risk !== 'user_data' && !isLocked(item)) {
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

async function inspectItem(id: string) {
  explainOpen.value = true;
  explainLoading.value = true;
  explainError.value = null;
  activeExplainId.value = id;
  try {
    explanation.value = await explain(id);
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
  <div class="relative flex h-full min-h-0">
    <div class="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto p-6">
      <PageHeader :title="t('scan.title')" :subtitle="t('scan.subtitle')">
        <template #actions>
          <Button variant="secondary" :disabled="loading" @click="runScan">
            {{ loading ? t('scan.scanning') : t('scan.rescan') }}
          </Button>
          <Button
            variant="primary"
            :loading="creatingPlan"
            :disabled="loading || creatingPlan || selectedIds.size === 0"
            @click="handleCreatePlan"
          >
            {{
              creatingPlan
                ? t('scan.creatingPlan')
                : t('scan.createPlan', { count: selectedIds.size })
            }}
          </Button>
        </template>
      </PageHeader>

      <div
        v-if="planError"
        role="alert"
        class="rounded-control border border-danger bg-danger-soft px-4 py-3 text-body text-danger"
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
        <p class="text-body tabular-nums text-muted" data-testid="scan-summary">
          {{
            t('scan.foundSummary', {
              count: visibleItems.length,
              size: sizeText(totalBytes, totalEstimate),
            })
          }}
          ·
          {{
            t('scan.selectedSummary', {
              count: selectedIds.size,
              size: sizeText(selectedBytes, selectedEstimate),
            })
          }}
        </p>

        <ScanToolbar v-model:search="searchQuery" v-model:risk="riskFilter" />

        <div
          v-if="groups.length === 0"
          class="rounded-card border border-dashed border-line py-12 text-center text-body text-muted"
        >
          {{ t('scan.emptyFiltered') }}
        </div>

        <div v-else class="flex flex-col gap-3">
          <ScanGroupSection
            v-for="group in groups"
            :key="group.category"
            :group="group"
            :total-bytes="totalBytes"
            :expanded="!collapsed.has(group.category)"
            :selected-ids="selectedIds"
            :active-id="activeExplainId"
            @toggle-expanded="toggleExpanded(group.category)"
            @toggle-group="toggleGroup(group.category)"
            @toggle-item="toggleItem"
            @explain="inspectItem"
          />
        </div>

        <footer class="flex flex-col gap-1 text-caption text-muted">
          <p v-if="totalEstimate">{{ t('scan.estimateNote') }}</p>
          <p>{{ t('scan.userDataNote') }}</p>
        </footer>
      </template>
    </div>

    <div
      v-if="explainOpen"
      class="absolute inset-y-0 right-0 z-10 flex shadow-lg"
      data-testid="explain-drawer"
    >
      <ExplainPanel
        :loading="explainLoading"
        :error="explainError"
        :explanation="explanation"
        @close="closeExplain"
      />
    </div>
  </div>
</template>
