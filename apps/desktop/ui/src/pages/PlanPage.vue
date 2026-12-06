<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { formatApiError } from '../api/errors';
import { getPlan, listPlans, type DesktopPlanView } from '../api/plans';
import PlanStatusChip from '../components/PlanStatusChip.vue';
import StateBlock from '../components/StateBlock.vue';
import RiskBadge from '../components/RiskBadge.vue';
import {
  formatTime,
  formatNativeCommand,
  formatPath,
  formatRelativeExpiry,
  shortHash,
  sortPlanItems,
} from '../format';
import { useCurrentPlan } from '../composables/useCurrentPlan';
import { formatBytes, t } from '../i18n';

const route = useRoute();
const router = useRouter();
const { currentPlanHash, setCurrentPlanHash } = useCurrentPlan();

const plans = ref<DesktopPlanView[]>([]);
const listLoading = ref(false);
const listError = ref<string | null>(null);

const selectedHash = ref<string | null>(null);
const selectedPlan = ref<DesktopPlanView | null>(null);
const detailLoading = ref(false);
const detailError = ref<string | null>(null);

let detailRequestId = 0;

const sortedItems = computed(() =>
  selectedPlan.value ? sortPlanItems(selectedPlan.value.items) : [],
);

const notUndoableCount = computed(
  () =>
    sortedItems.value.filter(
      (item) => !item.undoable || item.action.kind === 'native_command',
    ).length,
);

function routeHash(): string | null {
  const hash = route.query.hash;
  return typeof hash === 'string' && hash.length > 0 ? hash : null;
}

function formatItemCount(count: number): string {
  return count === 1 ? t('plan.itemCountOne') : t('plan.itemCount', { count });
}

function formatSize(bytes: number, estimate: boolean): string {
  return `${estimate ? '~' : ''}${formatBytes(bytes)}`;
}

async function loadPlanDetail(hash: string) {
  const reqId = ++detailRequestId;
  selectedHash.value = hash;
  setCurrentPlanHash(hash);
  detailLoading.value = true;
  detailError.value = null;
  try {
    const plan = await getPlan(hash);
    if (reqId !== detailRequestId) {
      return;
    }
    selectedPlan.value = plan;
  } catch (err) {
    if (reqId !== detailRequestId) {
      return;
    }
    selectedPlan.value = null;
    detailError.value = formatApiError(err, t('error.unknown'));
  } finally {
    if (reqId === detailRequestId) {
      detailLoading.value = false;
    }
  }
}

async function selectPlan(hash: string) {
  if (selectedHash.value === hash && selectedPlan.value?.plan_hash === hash) {
    return;
  }
  await loadPlanDetail(hash);
}

async function loadPlans(preferredHash?: string | null) {
  listLoading.value = true;
  listError.value = null;
  try {
    const loaded = await listPlans();
    plans.value = loaded;

    const target =
      preferredHash ??
      routeHash() ??
      (selectedHash.value && loaded.some((p) => p.plan_hash === selectedHash.value)
        ? selectedHash.value
        : null) ??
      (currentPlanHash.value && loaded.some((p) => p.plan_hash === currentPlanHash.value)
        ? currentPlanHash.value
        : null) ??
      loaded[0]?.plan_hash ??
      null;

    if (target) {
      await loadPlanDetail(target);
    } else {
      selectedHash.value = null;
      selectedPlan.value = null;
      detailError.value = null;
      setCurrentPlanHash(null);
    }
  } catch (err) {
    listError.value = formatApiError(err, t('error.unknown'));
  } finally {
    listLoading.value = false;
  }
}

function handleRefresh() {
  void loadPlans(selectedHash.value);
}

async function handleReviewAndApprove() {
  if (!selectedPlan.value || selectedPlan.value.status !== 'pending') {
    return;
  }
  await router.push({
    name: 'approve',
    query: { hash: selectedPlan.value.plan_hash },
  });
}

watch(
  () => route.query.hash,
  (next) => {
    if (typeof next === 'string' && next.length > 0 && next !== selectedHash.value) {
      void loadPlanDetail(next);
    }
  },
);

onMounted(() => {
  void loadPlans(routeHash());
});
</script>

<template>
  <div class="flex h-full min-h-0 flex-col">
    <header
      class="flex shrink-0 flex-wrap items-start justify-between gap-4 border-b border-line bg-surface px-6 py-4"
    >
      <div>
        <h1 class="text-xl font-semibold text-text">
          {{ t('plan.title') }}
        </h1>
        <p class="mt-1 text-sm text-muted">
          {{ t('plan.subtitle') }}
        </p>
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="rounded-md border border-line-strong bg-surface px-3 py-1.5 text-sm font-medium text-muted hover:bg-surface-2 disabled:opacity-50"
          :disabled="listLoading || detailLoading"
          @click="handleRefresh"
        >
          {{ listLoading ? t('plan.refreshing') : t('plan.refresh') }}
        </button>
      </div>
    </header>

    <StateBlock v-if="listLoading && plans.length === 0" class="m-6" kind="loading" :message="t('plan.loadingList')" />

    <StateBlock
  v-else-if="listError && plans.length === 0"
  class="m-6"
  kind="error"
  :title="t('plan.errorListTitle')"
  :message="listError"
  :retry-label="t('plan.retry')"
  @retry="handleRefresh"
/>

    <StateBlock v-else-if="plans.length === 0" class="m-6" kind="empty" :message="t('plan.emptyList')" />

    <div v-else class="flex min-h-0 flex-1">
      <aside
        class="flex w-80 shrink-0 flex-col border-r border-line bg-surface lg:w-96"
      >
        <div
          class="border-b border-line px-4 py-2.5 text-xs font-medium uppercase tracking-wide text-subtle"
        >
          {{ t('plan.savedPlans') }}
        </div>
        <div
          v-if="listError"
          role="alert"
          class="m-3 rounded-md border border-danger-line bg-danger-soft px-3 py-2 text-xs text-danger"
        >
          {{ listError }}
        </div>
        <ul class="flex-1 divide-y divide-line overflow-y-auto">
          <li v-for="plan in plans" :key="plan.plan_hash">
            <button
              type="button"
              :aria-pressed="selectedHash === plan.plan_hash"
              class="flex w-full flex-col gap-1.5 px-4 py-3 text-left transition hover:bg-surface-2"
              :class="
                selectedHash === plan.plan_hash
                  ? 'bg-accent-soft'
                  : ''
              "
              @click="selectPlan(plan.plan_hash)"
            >
              <div class="flex items-center justify-between gap-2">
                <span class="font-mono text-xs font-semibold text-text">
                  {{ shortHash(plan.plan_hash) }}
                </span>
                <PlanStatusChip :status="plan.status" />
              </div>
              <div
                class="flex items-center justify-between gap-2 text-xs text-muted tabular-nums"
              >
                <span>{{ formatItemCount(plan.totals.items) }}</span>
                <span class="font-mono font-medium">
                  {{ formatSize(plan.totals.bytes_reclaimable, plan.totals.estimate) }}
                </span>
              </div>
              <div class="text-xs text-subtle">
                <div>
                  {{ t('plan.created') }}: {{ formatTime(plan.created_at) }}
                </div>
                <div>
                  {{ t('plan.expires') }}: {{ formatTime(plan.expires_at) }}
                  ({{ formatRelativeExpiry(plan.expires_at) }})
                </div>
              </div>
            </button>
          </li>
        </ul>
      </aside>

      <section class="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto p-6">
        <StateBlock v-if="detailLoading" kind="loading" :message="t('plan.loadingDetail')" />

        <StateBlock
  v-else-if="detailError"
  kind="error"
  :title="t('plan.errorDetailTitle')"
  :message="detailError"
  :retry-label="selectedHash ? t('plan.retry') : undefined"
  @retry="selectedHash && loadPlanDetail(selectedHash)"
/>

        <div
          v-else-if="!selectedPlan"
          class="flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-line-strong py-16 text-sm text-subtle"
        >
          {{ t('plan.selectPrompt') }}
        </div>

        <template v-else>
          <div class="flex flex-wrap items-start justify-between gap-4">
            <div class="min-w-0">
              <div class="flex flex-wrap items-center gap-2">
                <h2 class="font-mono text-base font-semibold text-text">
                  {{ shortHash(selectedPlan.plan_hash) }}
                </h2>
                <PlanStatusChip :status="selectedPlan.status" />
              </div>
              <div
                class="mt-1 break-all font-mono text-xs text-subtle"
                :title="selectedPlan.plan_hash"
              >
                {{ t('plan.planHash') }}: {{ selectedPlan.plan_hash }}
              </div>
              <div class="mt-1.5 flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted">
                <span>
                  {{ t('plan.created') }}:
                  {{ formatTime(selectedPlan.created_at) }}
                </span>
                <span>
                  {{ t('plan.expires') }}:
                  {{ formatTime(selectedPlan.expires_at) }}
                  ({{ formatRelativeExpiry(selectedPlan.expires_at) }})
                </span>
              </div>
            </div>

            <button
              v-if="selectedPlan.status === 'pending'"
              type="button"
              class="rounded-md bg-accent px-3.5 py-1.5 text-sm font-medium text-accent-fg hover:bg-accent-hover"
              @click="handleReviewAndApprove"
            >
              {{ t('plan.reviewAndApprove') }}
            </button>
          </div>

          <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <div
              class="rounded-lg border border-line bg-surface p-4"
            >
              <div class="text-xs font-medium text-subtle">
                {{ t('plan.totals.items') }}
              </div>
              <div
                class="mt-1 text-lg font-semibold tabular-nums text-text"
              >
                {{ selectedPlan.totals.items }}
              </div>
            </div>
            <div
              class="rounded-lg border border-line bg-surface p-4"
            >
              <div class="text-xs font-medium text-subtle">
                {{ t('plan.totals.reclaimable') }}
              </div>
              <div
                class="mt-1 font-mono text-lg font-semibold tabular-nums text-text"
              >
                {{
                  formatSize(
                    selectedPlan.totals.bytes_reclaimable,
                    selectedPlan.totals.estimate,
                  )
                }}
              </div>
            </div>
            <div
              class="rounded-lg border border-line bg-surface p-4"
            >
              <div class="text-xs font-medium text-subtle">
                {{ t('plan.totals.logical') }}
              </div>
              <div
                class="mt-1 font-mono text-lg font-semibold tabular-nums text-text"
              >
                {{ formatBytes(selectedPlan.totals.bytes_logical) }}
              </div>
            </div>
          </div>

          <div
            v-if="notUndoableCount > 0"
            class="rounded-md border border-danger-line bg-danger-soft px-4 py-3 text-xs text-danger"
          >
            {{ t('plan.notUndoableNotice', { count: notUndoableCount }) }}
          </div>

          <div
            class="overflow-x-auto rounded-lg border border-line bg-surface"
          >
            <table class="w-full border-collapse text-left text-sm">
              <thead
                class="border-b border-line bg-surface-2 text-xs font-medium text-muted"
              >
                <tr>
                  <th class="px-3 py-2.5">{{ t('plan.columns.path') }}</th>
                  <th class="px-3 py-2.5">{{ t('plan.columns.category') }}</th>
                  <th class="px-3 py-2.5">{{ t('plan.columns.risk') }}</th>
                  <th class="px-3 py-2.5 text-right">{{ t('plan.columns.size') }}</th>
                  <th class="px-3 py-2.5">{{ t('plan.columns.reason') }}</th>
                </tr>
              </thead>
              <tbody class="divide-y divide-line">
                <tr
                  v-for="item in sortedItems"
                  :key="item.id"
                  class="transition hover:bg-surface-2"
                >
                  <td class="max-w-sm px-3 py-2.5 align-top">
                    <div class="flex flex-wrap items-center gap-1.5">
                      <span
                        class="break-all font-mono text-xs font-medium text-text"
                        :title="item.path"
                      >
                        {{ formatPath(item.path, selectedPlan.home_dir) }}
                      </span>
                      <span
                        v-if="!item.undoable || item.action.kind === 'native_command'"
                        class="inline-flex shrink-0 items-center rounded-full bg-danger-soft px-2 py-0.5 text-[11px] font-medium text-danger"
                      >
                        {{ t('plan.notUndoableBadge') }}
                      </span>
                    </div>
                    <div
                      v-if="formatNativeCommand(item.action)"
                      class="mt-1 font-mono text-xs text-subtle"
                    >
                      {{
                        t('plan.nativeCommand', {
                          cmd: formatNativeCommand(item.action) ?? '',
                        })
                      }}
                    </div>
                  </td>
                  <td
                    class="whitespace-nowrap px-3 py-2.5 align-top text-xs text-muted"
                  >
                    {{ t(`category.${item.category}`) }}
                  </td>
                  <td class="whitespace-nowrap px-3 py-2.5 align-top">
                    <RiskBadge :risk="item.risk" />
                  </td>
                  <td
                    class="whitespace-nowrap px-3 py-2.5 text-right align-top font-mono text-xs font-medium tabular-nums text-text"
                  >
                    {{ formatSize(item.bytes_reclaimable, item.estimate) }}
                  </td>
                  <td class="max-w-sm px-3 py-2.5 align-top text-xs">
                    <div class="text-text">{{ item.reason }}</div>
                    <div v-if="item.cost" class="mt-0.5 text-subtle">
                      {{ item.cost }}
                    </div>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>

          <footer
            v-if="selectedPlan.totals.estimate"
            class="text-xs text-subtle"
          >
            {{ t('plan.estimateNote') }}
          </footer>
        </template>
      </section>
    </div>
  </div>
</template>
