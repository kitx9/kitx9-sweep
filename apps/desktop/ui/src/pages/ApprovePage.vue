<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { approvalStatus } from '../api/approval';
import { policyGaps, type PolicyGapItem } from '../api/policy';
import { formatApiError, isErrorView, isPendingApproval } from '../api/errors';
import {
  applyPlan,
  approvePlan,
  getPlan,
  listPlans,
  type DesktopPlanView,
  type PlanStatus,
} from '../api/plans';
import type { ApplyReport, Approval, PendingApproval } from '../api/types.gen';
import ApprovedPanel from '../components/approve/ApprovedPanel.vue';
import CodeEntry from '../components/approve/CodeEntry.vue';
import PlanPicker from '../components/approve/PlanPicker.vue';
import PlanSummary from '../components/approve/PlanSummary.vue';
import StateBlock from '../components/StateBlock.vue';
import Card from '../components/ui/Card.vue';
import PageHeader from '../components/ui/PageHeader.vue';
import { sortPlanItems } from '../format';
import { t, tp } from '../i18n';

const route = useRoute();
const router = useRouter();

const hash = computed(() => {
  const q = route.query.hash;
  return typeof q === 'string' && q.length > 0 ? q : null;
});

const loading = ref(false);
const loadError = ref<string | null>(null);
const pending = ref<DesktopPlanView[]>([]);
const plan = ref<DesktopPlanView | null>(null);
// Engine-reported lifecycle state; the page never recomputes it.
const status = ref<PlanStatus>('pending');

const code = ref('');
const submitting = ref(false);
const codeError = ref<string | null>(null);
const attemptsLeft = ref(3);
const locked = ref(false);

const approval = ref<Approval | null>(null);
const applying = ref(false);
const applyError = ref<string | null>(null);
const report = ref<ApplyReport | null>(null);
// Set when apply found the plan waiting for approval (`pending@1`).
const waiting = ref<PendingApproval | null>(null);
// Why auto-approve did not run this plan; empty when it is off or covers it.
const gaps = ref<PolicyGapItem[]>([]);

// Plans that cannot be undone come first, with a warning.
const sortedItems = computed(() => (plan.value ? sortPlanItems(plan.value.items) : []));
const irreversibleCount = computed(() => sortedItems.value.filter((i) => !i.undoable).length);

// The reasons from the engine, or from the `pending@1` an apply returned.
const shownGaps = computed(() => {
  const fromApply = waiting.value?.policy_gaps ?? [];
  const all = fromApply.length > 0 ? fromApply : gaps.value;
  // With auto-approve off there is nothing to explain: every plan asks.
  return all.filter((g) => g.code !== 'policy_off');
});

// Why this plan cannot be approved, if it cannot.
const blockedReason = computed<string | null>(() => {
  if (status.value === 'applied') return t('approve.blockedApplied');
  if (status.value === 'expired') return t('approve.blockedExpired');
  return null;
});
// An approved plan goes straight to Apply, without a second approval.
const showApproved = computed(() => status.value === 'approved' || report.value !== null);
const canType = computed(() => !blockedReason.value && !locked.value && !submitting.value);

async function loadPlan(h: string) {
  loading.value = true;
  loadError.value = null;
  plan.value = null;
  approval.value = null;
  report.value = null;
  waiting.value = null;
  gaps.value = [];
  code.value = '';
  codeError.value = null;
  status.value = 'pending';
  try {
    const [p, attempts] = await Promise.all([getPlan(h), approvalStatus(h)]);
    plan.value = p;
    status.value = p.status;
    attemptsLeft.value = attempts.attempts_left;
    locked.value = attempts.locked;
    if (p.status === 'pending') {
      // Read-only: it explains, it never applies. A failure only hides the note.
      gaps.value = await policyGaps(h).catch(() => []);
    }
  } catch (err) {
    loadError.value = formatApiError(err, t('approve.loadFailed'));
  } finally {
    loading.value = false;
  }
}

async function loadPending() {
  loading.value = true;
  loadError.value = null;
  plan.value = null;
  try {
    const plans = await listPlans();
    pending.value = plans.filter((p) => p.status === 'pending');
  } catch (err) {
    loadError.value = formatApiError(err, t('approve.loadFailed'));
  } finally {
    loading.value = false;
  }
}

function refresh() {
  if (hash.value) void loadPlan(hash.value);
  else void loadPending();
}

onMounted(refresh);
watch(hash, refresh);

function pick(p: DesktopPlanView) {
  void router.push({ name: 'approve', query: { hash: p.plan_hash } });
}

async function submit() {
  if (!plan.value || !canType.value || code.value.length !== 4) return;
  submitting.value = true;
  codeError.value = null;
  try {
    approval.value = await approvePlan(plan.value.plan_hash, code.value);
    waiting.value = null;
    status.value = 'approved';
  } catch (err) {
    code.value = '';
    // The backend owns the attempt counter; ask it instead of counting here.
    try {
      const attempts = await approvalStatus(plan.value.plan_hash);
      attemptsLeft.value = attempts.attempts_left;
      locked.value = attempts.locked;
    } catch {
      /* keep the previous counter */
    }
    if (locked.value) {
      codeError.value = t('approve.locked');
    } else if (isErrorView(err) && err.code === 'approval_denied') {
      codeError.value = tp('approve.wrongCode', attemptsLeft.value, { left: attemptsLeft.value });
    } else {
      codeError.value = formatApiError(err, t('approve.failed'));
    }
  } finally {
    submitting.value = false;
  }
}

async function apply() {
  if (!plan.value || status.value !== 'approved') return;
  applying.value = true;
  applyError.value = null;
  try {
    const result = await applyPlan(plan.value.plan_hash);
    if (isPendingApproval(result)) {
      // Not an error: the approval is gone (e.g. expired), so ask again.
      waiting.value = result;
      approval.value = null;
      status.value = 'pending';
    } else {
      waiting.value = null;
      report.value = result;
      status.value = 'applied';
    }
  } catch (err) {
    applyError.value = formatApiError(err, t('approve.applyFailed'));
  } finally {
    applying.value = false;
  }
}
</script>

<template>
  <div class="h-full min-h-0 overflow-y-auto p-page">
    <div class="mx-auto flex max-w-[720px] flex-col gap-6">
      <PageHeader :title="t('approve.title')" :subtitle="t('approve.subtitle')" />

      <StateBlock v-if="loading" kind="loading" :message="t('approve.loading')" />

      <StateBlock
        v-else-if="loadError"
        kind="error"
        :title="t('approve.errorTitle')"
        :message="loadError"
        :retry-label="t('approve.retry')"
        @retry="refresh"
      />

      <!-- Picker -->
      <template v-else-if="!hash">
        <StateBlock
          v-if="pending.length === 0"
          kind="empty"
          data-testid="approve-empty"
          :message="t('approve.empty')"
        />
        <PlanPicker v-else :plans="pending" @pick="pick" />
      </template>

      <!-- Plan -->
      <template v-else-if="plan">
        <PlanSummary
          :plan="plan"
          :items="sortedItems"
          :status="status"
          :irreversible-count="irreversibleCount"
        />

        <!-- Blocked -->
        <div
          v-if="blockedReason && !showApproved"
          role="alert"
          data-testid="blocked"
          class="rounded-card border border-line bg-surface-2 px-4 py-3 text-sm text-text"
        >
          {{ blockedReason }}
        </div>

        <!-- Approved, then applied -->
        <ApprovedPanel
          v-else-if="showApproved"
          :approval="approval"
          :report="report"
          :applying="applying"
          :apply-error="applyError"
          @apply="apply"
        />

        <!-- Confirm -->
        <Card v-else>
          <div
            v-if="waiting"
            role="status"
            data-testid="waiting"
            class="mb-5 rounded-control border border-pending bg-pending-soft px-4 py-3 text-sm text-text"
          >
            <div class="font-semibold">{{ t('approve.waitingTitle') }}</div>
            <p class="mt-1 text-muted">
              {{ t('approve.waitingBody', { code: waiting.confirmation_code, how: waiting.how }) }}
            </p>
          </div>
          <div
            v-if="shownGaps.length > 0"
            role="status"
            data-testid="policy-gaps"
            class="mb-5 rounded-control border border-line bg-surface-2 px-4 py-3 text-sm text-text"
          >
            <div class="font-semibold">{{ t('approve.policyGapsTitle') }}</div>
            <ul class="mt-1 list-disc space-y-0.5 pl-5 text-muted">
              <li v-for="g in shownGaps" :key="g.code" :data-gap="g.code">{{ g.message }}</li>
            </ul>
          </div>
          <CodeEntry
            v-model="code"
            :shown-code="plan.confirmation_code"
            :disabled="!canType"
            :submitting="submitting"
            :attempts-left="attemptsLeft"
            :locked="locked"
            :error="codeError"
            @submit="submit"
          />
        </Card>
      </template>
    </div>
  </div>
</template>
