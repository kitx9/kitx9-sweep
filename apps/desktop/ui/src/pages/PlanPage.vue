<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { formatApiError } from '../api/errors';
import { getPlan, listPlans, type DesktopPlanView } from '../api/plans';
import PlanStatusChip from '../components/PlanStatusChip.vue';
import RiskBadge from '../components/RiskBadge.vue';
import {
  formatLocalTime,
  formatNativeCommand,
  formatPathWithTilde,
  formatRelativeExpiry,
  shortHash,
  sortPlanItems,
} from '../components/planFormat';
import { useCurrentPlan } from '../composables/useCurrentPlan';
import { currentLang, formatBytes, t } from '../i18n';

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
      (item) => !item.undoable || item.action.kind === 'native-command',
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
      class="flex shrink-0 flex-wrap items-start justify-between gap-4 border-b border-slate-200 bg-white px-6 py-4 dark:border-slate-800 dark:bg-slate-900"
    >
      <div>
        <h1 class="text-xl font-semibold text-slate-900 dark:text-slate-100">
          {{ t('plan.title') }}
        </h1>
        <p class="mt-1 text-sm text-slate-600 dark:text-slate-400">
          {{ t('plan.subtitle') }}
        </p>
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="rounded-md border border-slate-300 bg-white px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:bg-slate-800"
          :disabled="listLoading || detailLoading"
          @click="handleRefresh"
        >
          {{ listLoading ? t('plan.refreshing') : t('plan.refresh') }}
        </button>
      </div>
    </header>

    <div
      v-if="listLoading && plans.length === 0"
      class="m-6 flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-slate-300 py-16 text-sm text-slate-500 dark:border-slate-700 dark:text-slate-400"
    >
      {{ t('plan.loadingList') }}
    </div>

    <div
      v-else-if="listError && plans.length === 0"
      role="alert"
      class="m-6 flex flex-col items-start gap-3 rounded-lg border border-rose-200 bg-rose-50 p-5 dark:border-rose-900 dark:bg-rose-950/50"
    >
      <div class="text-sm font-semibold text-rose-900 dark:text-rose-100">
        {{ t('plan.errorListTitle') }}
      </div>
      <p class="text-sm text-rose-800 dark:text-rose-200">{{ listError }}</p>
      <button
        type="button"
        class="rounded-md bg-rose-700 px-3 py-1.5 text-xs font-medium text-white hover:bg-rose-800 dark:bg-rose-600 dark:hover:bg-rose-500"
        @click="handleRefresh"
      >
        {{ t('plan.retry') }}
      </button>
    </div>

    <div
      v-else-if="plans.length === 0"
      class="m-6 flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-slate-300 py-16 text-sm text-slate-500 dark:border-slate-700 dark:text-slate-400"
    >
      {{ t('plan.emptyList') }}
    </div>

    <div v-else class="flex min-h-0 flex-1">
      <aside
        class="flex w-80 shrink-0 flex-col border-r border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-900 lg:w-96"
      >
        <div
          class="border-b border-slate-200 px-4 py-2.5 text-xs font-medium uppercase tracking-wide text-slate-500 dark:border-slate-800 dark:text-slate-400"
        >
          {{ t('plan.savedPlans') }}
        </div>
        <div
          v-if="listError"
          role="alert"
          class="m-3 rounded-md border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-800 dark:border-rose-900 dark:bg-rose-950/50 dark:text-rose-200"
        >
          {{ listError }}
        </div>
        <ul class="flex-1 divide-y divide-slate-200 overflow-y-auto dark:divide-slate-800">
          <li v-for="plan in plans" :key="plan.plan_hash">
            <button
              type="button"
              :aria-pressed="selectedHash === plan.plan_hash"
              class="flex w-full flex-col gap-1.5 px-4 py-3 text-left transition hover:bg-slate-50 dark:hover:bg-slate-800/50"
              :class="
                selectedHash === plan.plan_hash
                  ? 'bg-blue-50/80 dark:bg-blue-950/30'
                  : ''
              "
              @click="selectPlan(plan.plan_hash)"
            >
              <div class="flex items-center justify-between gap-2">
                <span class="font-mono text-xs font-semibold text-slate-900 dark:text-slate-100">
                  {{ shortHash(plan.plan_hash) }}
                </span>
                <PlanStatusChip :status="plan.status" />
              </div>
              <div
                class="flex items-center justify-between gap-2 text-xs text-slate-700 tabular-nums dark:text-slate-300"
              >
                <span>{{ formatItemCount(plan.totals.items) }}</span>
                <span class="font-mono font-medium">
                  {{ formatSize(plan.totals.bytes_reclaimable, plan.totals.estimate) }}
                </span>
              </div>
              <div class="text-xs text-slate-500 dark:text-slate-400">
                <div>
                  {{ t('plan.created') }}: {{ formatLocalTime(plan.created_at, currentLang) }}
                </div>
                <div>
                  {{ t('plan.expires') }}: {{ formatLocalTime(plan.expires_at, currentLang) }}
                  ({{ formatRelativeExpiry(plan.expires_at) }})
                </div>
              </div>
            </button>
          </li>
        </ul>
      </aside>

      <section class="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto p-6">
        <div
          v-if="detailLoading"
          class="flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-slate-300 py-16 text-sm text-slate-500 dark:border-slate-700 dark:text-slate-400"
        >
          {{ t('plan.loadingDetail') }}
        </div>

        <div
          v-else-if="detailError"
          role="alert"
          class="flex flex-col items-start gap-3 rounded-lg border border-rose-200 bg-rose-50 p-5 dark:border-rose-900 dark:bg-rose-950/50"
        >
          <div class="text-sm font-semibold text-rose-900 dark:text-rose-100">
            {{ t('plan.errorDetailTitle') }}
          </div>
          <p class="text-sm text-rose-800 dark:text-rose-200">{{ detailError }}</p>
          <button
            v-if="selectedHash"
            type="button"
            class="rounded-md bg-rose-700 px-3 py-1.5 text-xs font-medium text-white hover:bg-rose-800 dark:bg-rose-600 dark:hover:bg-rose-500"
            @click="loadPlanDetail(selectedHash)"
          >
            {{ t('plan.retry') }}
          </button>
        </div>

        <div
          v-else-if="!selectedPlan"
          class="flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-slate-300 py-16 text-sm text-slate-500 dark:border-slate-700 dark:text-slate-400"
        >
          {{ t('plan.selectPrompt') }}
        </div>

        <template v-else>
          <div class="flex flex-wrap items-start justify-between gap-4">
            <div class="min-w-0">
              <div class="flex flex-wrap items-center gap-2">
                <h2 class="font-mono text-base font-semibold text-slate-900 dark:text-slate-100">
                  {{ shortHash(selectedPlan.plan_hash) }}
                </h2>
                <PlanStatusChip :status="selectedPlan.status" />
              </div>
              <div
                class="mt-1 break-all font-mono text-xs text-slate-500 dark:text-slate-400"
                :title="selectedPlan.plan_hash"
              >
                {{ t('plan.planHash') }}: {{ selectedPlan.plan_hash }}
              </div>
              <div class="mt-1.5 flex flex-wrap gap-x-4 gap-y-1 text-xs text-slate-600 dark:text-slate-400">
                <span>
                  {{ t('plan.created') }}:
                  {{ formatLocalTime(selectedPlan.created_at, currentLang) }}
                </span>
                <span>
                  {{ t('plan.expires') }}:
                  {{ formatLocalTime(selectedPlan.expires_at, currentLang) }}
                  ({{ formatRelativeExpiry(selectedPlan.expires_at) }})
                </span>
              </div>
            </div>

            <button
              v-if="selectedPlan.status === 'pending'"
              type="button"
              class="rounded-md bg-blue-600 px-3.5 py-1.5 text-sm font-medium text-white hover:bg-blue-700 dark:bg-blue-500 dark:hover:bg-blue-400"
              @click="handleReviewAndApprove"
            >
              {{ t('plan.reviewAndApprove') }}
            </button>
          </div>

          <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <div
              class="rounded-lg border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900"
            >
              <div class="text-xs font-medium text-slate-500 dark:text-slate-400">
                {{ t('plan.totals.items') }}
              </div>
              <div
                class="mt-1 text-lg font-semibold tabular-nums text-slate-900 dark:text-slate-100"
              >
                {{ selectedPlan.totals.items }}
              </div>
            </div>
            <div
              class="rounded-lg border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900"
            >
              <div class="text-xs font-medium text-slate-500 dark:text-slate-400">
                {{ t('plan.totals.reclaimable') }}
              </div>
              <div
                class="mt-1 font-mono text-lg font-semibold tabular-nums text-slate-900 dark:text-slate-100"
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
              class="rounded-lg border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900"
            >
              <div class="text-xs font-medium text-slate-500 dark:text-slate-400">
                {{ t('plan.totals.logical') }}
              </div>
              <div
                class="mt-1 font-mono text-lg font-semibold tabular-nums text-slate-900 dark:text-slate-100"
              >
                {{ formatBytes(selectedPlan.totals.bytes_logical) }}
              </div>
            </div>
          </div>

          <div
            v-if="notUndoableCount > 0"
            class="rounded-md border border-amber-200 bg-amber-50 px-4 py-3 text-xs text-amber-900 dark:border-amber-900/70 dark:bg-amber-950/40 dark:text-amber-200"
          >
            {{ t('plan.notUndoableNotice', { count: notUndoableCount }) }}
          </div>

          <div
            class="overflow-x-auto rounded-lg border border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-900"
          >
            <table class="w-full border-collapse text-left text-sm">
              <thead
                class="border-b border-slate-200 bg-slate-50 text-xs font-medium text-slate-600 dark:border-slate-800 dark:bg-slate-800/60 dark:text-slate-300"
              >
                <tr>
                  <th class="px-3 py-2.5">{{ t('plan.columns.path') }}</th>
                  <th class="px-3 py-2.5">{{ t('plan.columns.category') }}</th>
                  <th class="px-3 py-2.5">{{ t('plan.columns.risk') }}</th>
                  <th class="px-3 py-2.5 text-right">{{ t('plan.columns.size') }}</th>
                  <th class="px-3 py-2.5">{{ t('plan.columns.reason') }}</th>
                </tr>
              </thead>
              <tbody class="divide-y divide-slate-200 dark:divide-slate-800">
                <tr
                  v-for="item in sortedItems"
                  :key="item.id"
                  class="transition hover:bg-slate-50 dark:hover:bg-slate-800/40"
                >
                  <td class="max-w-sm px-3 py-2.5 align-top">
                    <div class="flex flex-wrap items-center gap-1.5">
                      <span
                        class="break-all font-mono text-xs font-medium text-slate-900 dark:text-slate-100"
                        :title="item.path"
                      >
                        {{ formatPathWithTilde(item.path, selectedPlan.home_dir) }}
                      </span>
                      <span
                        v-if="!item.undoable || item.action.kind === 'native-command'"
                        class="inline-flex shrink-0 items-center rounded-full bg-rose-100 px-2 py-0.5 text-[11px] font-medium text-rose-800 dark:bg-rose-950/70 dark:text-rose-300"
                      >
                        {{ t('plan.notUndoableBadge') }}
                      </span>
                    </div>
                    <div
                      v-if="formatNativeCommand(item.action)"
                      class="mt-1 font-mono text-xs text-slate-500 dark:text-slate-400"
                    >
                      {{
                        t('plan.nativeCommand', {
                          cmd: formatNativeCommand(item.action) ?? '',
                        })
                      }}
                    </div>
                  </td>
                  <td
                    class="whitespace-nowrap px-3 py-2.5 align-top text-xs text-slate-700 dark:text-slate-300"
                  >
                    {{ t(`category.${item.category}`) }}
                  </td>
                  <td class="whitespace-nowrap px-3 py-2.5 align-top">
                    <RiskBadge :risk="item.risk" />
                  </td>
                  <td
                    class="whitespace-nowrap px-3 py-2.5 text-right align-top font-mono text-xs font-medium tabular-nums text-slate-900 dark:text-slate-100"
                  >
                    {{ formatSize(item.bytes_reclaimable, item.estimate) }}
                  </td>
                  <td class="max-w-sm px-3 py-2.5 align-top text-xs">
                    <div class="text-slate-800 dark:text-slate-200">{{ item.reason }}</div>
                    <div v-if="item.cost" class="mt-0.5 text-slate-500 dark:text-slate-400">
                      {{ item.cost }}
                    </div>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>

          <footer
            v-if="selectedPlan.totals.estimate"
            class="text-xs text-slate-500 dark:text-slate-400"
          >
            {{ t('plan.estimateNote') }}
          </footer>
        </template>
      </section>
    </div>
  </div>
</template>
