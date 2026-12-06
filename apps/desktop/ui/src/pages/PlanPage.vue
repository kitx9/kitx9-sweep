<script setup lang="ts">
import { onMounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { formatApiError } from '../api/errors';
import { getPlan, listPlans, type DesktopPlanView } from '../api/plans';
import StateBlock from '../components/StateBlock.vue';
import Button from '../components/ui/Button.vue';
import EmptyState from '../components/ui/EmptyState.vue';
import PageHeader from '../components/ui/PageHeader.vue';
import PlanDetail from '../components/plan/PlanDetail.vue';
import PlanList from '../components/plan/PlanList.vue';
import { useCurrentPlan } from '../composables/useCurrentPlan';
import { t } from '../i18n';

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

function routeHash(): string | null {
  const hash = route.query.hash;
  return typeof hash === 'string' && hash.length > 0 ? hash : null;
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

function handleViewRuns() {
  void router.push({ name: 'runs' });
}

function handleGoScan() {
  void router.push({ name: 'scan' });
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
  <div class="flex h-full min-h-0 flex-col bg-bg">
    <header class="shrink-0 border-b border-line bg-surface px-page py-4">
      <PageHeader :title="t('plan.title')" :subtitle="t('plan.subtitle')">
        <template #actions>
          <Button
            variant="secondary"
            size="sm"
            :disabled="listLoading || detailLoading"
            @click="handleRefresh"
          >
            {{ listLoading ? t('plan.refreshing') : t('plan.refresh') }}
          </Button>
        </template>
      </PageHeader>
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

    <EmptyState
      v-else-if="plans.length === 0"
      class="m-6"
      :title="t('plan.emptyTitle')"
      :body="t('plan.emptyList')"
    >
      <template #action>
        <Button variant="primary" @click="handleGoScan">{{ t('plan.goToScan') }}</Button>
      </template>
    </EmptyState>

    <div v-else class="flex min-h-0 flex-1">
      <PlanList :plans="plans" :selected-hash="selectedHash" :error="listError" @select="selectPlan" />

      <section class="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto p-page">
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
          class="flex flex-1 flex-col items-center justify-center rounded-card border border-dashed border-line py-16 text-sm text-muted"
        >
          {{ t('plan.selectPrompt') }}
        </div>

        <PlanDetail
          v-else
          :plan="selectedPlan"
          @approve="handleReviewAndApprove"
          @view-runs="handleViewRuns"
        />
      </section>
    </div>
  </div>
</template>
