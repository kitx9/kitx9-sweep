<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { approvalStatus } from '../api/approval';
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
import StateBlock from '../components/StateBlock.vue';
import PlanStatusChip from '../components/PlanStatusChip.vue';
import RiskBadge from '../components/RiskBadge.vue';
import { formatPath, formatTime, shortHash, sortPlanItems } from '../format';
import { formatBytes, t } from '../i18n';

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

// Plans that cannot be undone come first, with a warning.
const sortedItems = computed(() => (plan.value ? sortPlanItems(plan.value.items) : []));
const irreversibleCount = computed(() => sortedItems.value.filter((i) => !i.undoable).length);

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
  code.value = '';
  codeError.value = null;
  status.value = 'pending';
  try {
    const [p, attempts] = await Promise.all([getPlan(h), approvalStatus(h)]);
    plan.value = p;
    status.value = p.status;
    attemptsLeft.value = attempts.attempts_left;
    locked.value = attempts.locked;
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
      codeError.value = t('approve.wrongCode', { left: attemptsLeft.value });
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

function onInput(e: Event) {
  const el = e.target as HTMLInputElement;
  code.value = el.value.replace(/[^0-9a-zA-Z]/g, '').toUpperCase().slice(0, 4);
  el.value = code.value;
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-5 overflow-y-auto p-6">
    <header>
      <h1 class="text-xl font-semibold text-slate-900 dark:text-slate-100">
        {{ t('approve.title') }}
      </h1>
      <p class="mt-1 text-sm text-slate-600 dark:text-slate-400">{{ t('approve.subtitle') }}</p>
    </header>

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
      <StateBlock v-if="pending.length === 0" kind="empty" data-testid="approve-empty" :message="t('approve.empty')" />
      <ul v-else class="flex flex-col gap-2">
        <li v-for="p in pending" :key="p.plan_hash">
          <button
            type="button"
            class="flex w-full items-center justify-between gap-4 rounded-lg border border-slate-200 bg-white px-4 py-3 text-left text-sm hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-900 dark:hover:bg-slate-800"
            @click="pick(p)"
          >
            <span class="font-mono text-slate-900 dark:text-slate-100">{{ shortHash(p.plan_hash) }}</span>
            <span class="text-xs text-slate-600 tabular-nums dark:text-slate-400">
              {{ t('approve.itemCount', { count: p.totals.items }) }} ·
              {{ formatBytes(p.totals.bytes_reclaimable) }} ·
              {{ t('approve.expiresAt', { when: formatTime(p.expires_at) }) }}
            </span>
          </button>
        </li>
      </ul>
    </template>

    <!-- Plan -->
    <template v-else-if="plan">
      <section
        class="rounded-lg border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900"
      >
        <dl class="grid grid-cols-2 gap-4 text-sm sm:grid-cols-5">
          <div>
            <dt class="text-xs text-slate-500 dark:text-slate-400">{{ t('approve.hash') }}</dt>
            <dd class="font-mono text-slate-900 dark:text-slate-100" data-testid="short-hash">
              {{ shortHash(plan.plan_hash) }}
            </dd>
          </div>
          <div>
            <dt class="text-xs text-slate-500 dark:text-slate-400">{{ t('approve.items') }}</dt>
            <dd class="tabular-nums text-slate-900 dark:text-slate-100">{{ plan.totals.items }}</dd>
          </div>
          <div>
            <dt class="text-xs text-slate-500 dark:text-slate-400">{{ t('approve.total') }}</dt>
            <dd class="tabular-nums text-slate-900 dark:text-slate-100">
              {{ plan.totals.estimate ? '~' : '' }}{{ formatBytes(plan.totals.bytes_reclaimable) }}
            </dd>
          </div>
          <div>
            <dt class="text-xs text-slate-500 dark:text-slate-400">{{ t('approve.status') }}</dt>
            <dd><PlanStatusChip :status="status" /></dd>
          </div>
          <div>
            <dt class="text-xs text-slate-500 dark:text-slate-400">{{ t('approve.expires') }}</dt>
            <dd class="text-slate-900 dark:text-slate-100">{{ formatTime(plan.expires_at) }}</dd>
          </div>
        </dl>
      </section>

      <div
        v-if="irreversibleCount > 0"
        role="alert"
        data-testid="irreversible-warning"
        class="rounded-md border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-900 dark:border-amber-800 dark:bg-amber-950/50 dark:text-amber-200"
      >
        <div class="font-semibold">{{ t('approve.irreversibleTitle', { count: irreversibleCount }) }}</div>
        <p class="mt-1">{{ t('approve.irreversibleBody') }}</p>
      </div>

      <ul
        class="divide-y divide-slate-200 rounded-lg border border-slate-200 bg-white text-sm dark:divide-slate-800 dark:border-slate-800 dark:bg-slate-900"
      >
        <li
          v-for="item in sortedItems"
          :key="item.id"
          class="flex items-center justify-between gap-3 px-4 py-2.5"
          :data-undoable="item.undoable"
        >
          <div class="min-w-0">
            <div class="truncate font-mono text-xs text-slate-900 dark:text-slate-100" :title="item.path">
              {{ formatPath(item.path, plan.home_dir) }}
            </div>
            <div v-if="!item.undoable" class="text-xs font-medium text-amber-700 dark:text-amber-300">
              {{ t('approve.notUndoable') }}
            </div>
          </div>
          <div class="flex shrink-0 items-center gap-3">
            <RiskBadge :risk="item.risk" />
            <span class="w-20 text-right text-xs tabular-nums text-slate-600 dark:text-slate-400">
              {{ formatBytes(item.bytes_reclaimable) }}
            </span>
          </div>
        </li>
      </ul>

      <!-- Blocked -->
      <div
        v-if="blockedReason && !showApproved"
        role="alert"
        data-testid="blocked"
        class="rounded-md border border-slate-300 bg-slate-100 px-4 py-3 text-sm text-slate-800 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200"
      >
        {{ blockedReason }}
      </div>

      <!-- Approved -->
      <section
        v-else-if="showApproved"
        data-testid="approved"
        class="flex flex-col gap-3 rounded-lg border border-emerald-200 bg-emerald-50 p-4 text-sm dark:border-emerald-900 dark:bg-emerald-950/40"
      >
        <div class="font-semibold text-emerald-900 dark:text-emerald-100">
          {{ t('approve.approvedTitle') }}
        </div>
        <p v-if="approval" class="text-emerald-800 dark:text-emerald-200">
          {{ t('approve.approvedBy', { by: approval.by, when: formatTime(approval.at) }) }}
        </p>
        <p class="text-emerald-800 dark:text-emerald-200">{{ t('approve.agentCanApply') }}</p>

        <div v-if="report" data-testid="report" class="rounded-md bg-white/70 p-3 dark:bg-slate-900/60">
          <div class="font-semibold text-slate-900 dark:text-slate-100">{{ t('approve.reportTitle') }}</div>
          <dl class="mt-2 grid grid-cols-2 gap-2 text-slate-800 dark:text-slate-200 sm:grid-cols-4">
            <div>
              <dt class="text-xs text-slate-500 dark:text-slate-400">{{ t('approve.freedNow') }}</dt>
              <dd class="tabular-nums">{{ formatBytes(report.freed_now) }}</dd>
            </div>
            <div>
              <dt class="text-xs text-slate-500 dark:text-slate-400">{{ t('approve.pendingTrash') }}</dt>
              <dd class="tabular-nums">{{ formatBytes(report.pending_trash) }}</dd>
            </div>
            <div>
              <dt class="text-xs text-slate-500 dark:text-slate-400">{{ t('approve.skipped') }}</dt>
              <dd class="tabular-nums">{{ report.skipped.length }}</dd>
            </div>
            <div>
              <dt class="text-xs text-slate-500 dark:text-slate-400">{{ t('approve.runId') }}</dt>
              <dd class="font-mono">{{ report.run_id }}</dd>
            </div>
          </dl>
          <router-link
            to="/runs"
            class="mt-3 inline-block text-blue-700 underline dark:text-blue-300"
          >
            {{ t('approve.viewRuns') }}
          </router-link>
        </div>
        <template v-else>
          <div
            v-if="applyError"
            role="alert"
            class="rounded-md border border-rose-200 bg-rose-50 px-3 py-2 text-rose-800 dark:border-rose-900 dark:bg-rose-950/50 dark:text-rose-200"
          >
            {{ applyError }}
          </div>
          <div>
            <button
              type="button"
              class="rounded-md bg-blue-600 px-3.5 py-1.5 text-sm font-medium text-white hover:bg-blue-700 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-blue-500 dark:hover:bg-blue-400"
              :disabled="applying"
              @click="apply"
            >
              {{ applying ? t('approve.applying') : t('approve.applyNow') }}
            </button>
          </div>
        </template>
      </section>

      <!-- Confirm -->
      <form
        v-else
        class="flex flex-col gap-4 rounded-lg border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900"
        @submit.prevent="submit"
      >
        <div
          v-if="waiting"
          role="status"
          data-testid="waiting"
          class="rounded-md border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-900 dark:border-amber-800 dark:bg-amber-950/50 dark:text-amber-200"
        >
          <div class="font-semibold">{{ t('approve.waitingTitle') }}</div>
          <p class="mt-1">
            {{ t('approve.waitingBody', { code: waiting.confirmation_code, how: waiting.how }) }}
          </p>
        </div>
        <div
          class="inline-flex w-fit flex-col gap-1 rounded-md border border-slate-300 bg-slate-50 px-4 py-2 dark:border-slate-700 dark:bg-slate-800"
        >
          <span class="text-xs text-slate-500 dark:text-slate-400">{{ t('approve.codeShown') }}</span>
          <span
            data-testid="shown-code"
            class="select-none font-mono text-2xl font-semibold tracking-[0.3em] text-slate-900 dark:text-slate-100"
          >
            {{ plan.confirmation_code }}
          </span>
        </div>
        <p class="text-sm text-slate-600 dark:text-slate-400">{{ t('approve.codeHelp') }}</p>
        <div class="flex flex-wrap items-center gap-3">
          <label class="text-sm font-medium text-slate-800 dark:text-slate-200" for="approve-code">
            {{ t('approve.codeLabel') }}
          </label>
          <input
            id="approve-code"
            data-testid="code-input"
            type="text"
            :value="code"
            maxlength="4"
            size="4"
            autocomplete="off"
            autocorrect="off"
            autocapitalize="characters"
            spellcheck="false"
            :disabled="!canType"
            class="w-28 rounded-md border border-slate-300 bg-white px-3 py-1.5 text-center font-mono text-lg uppercase tracking-[0.3em] text-slate-900 focus:border-blue-500 focus:outline-none disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100"
            @input="onInput"
            @paste.prevent
            @drop.prevent
            @dragover.prevent
          />
          <button
            type="submit"
            class="rounded-md bg-blue-600 px-3.5 py-1.5 text-sm font-medium text-white hover:bg-blue-700 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-blue-500 dark:hover:bg-blue-400"
            :disabled="!canType || code.length !== 4"
          >
            {{ submitting ? t('approve.approving') : t('approve.approve') }}
          </button>
        </div>
        <p
          v-if="codeError"
          role="alert"
          data-testid="code-error"
          class="text-sm text-rose-700 dark:text-rose-300"
        >
          {{ codeError }}
        </p>
        <p
          v-if="locked && !codeError"
          role="alert"
          data-testid="locked"
          class="text-sm text-rose-700 dark:text-rose-300"
        >
          {{ t('approve.locked') }}
        </p>
      </form>
    </template>
  </div>
</template>
