<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { approvalStatus } from '../../api/approval';
import { formatApiError, isErrorView } from '../../api/errors';
import {
  getPolicy,
  POLICY_ATTEMPTS_KEY,
  proposePolicy,
  setPolicy,
  turnOffPolicy,
  type PolicyProposal,
  type PolicySettings,
  type PolicyStatus,
} from '../../api/policy';
import { formatTime } from '../../format';
import { t, tp } from '../../i18n';
import { formatSize } from '../../format';
import CodeEntry from '../approve/CodeEntry.vue';
import StateBlock from '../StateBlock.vue';
import Badge from '../ui/Badge.vue';
import Button from '../ui/Button.vue';
import Card from '../ui/Card.vue';
import Switch from '../ui/Switch.vue';

const GIB = 1024 ** 3;
const DAY_MS = 86_400_000;
const SIZE_PRESETS = [1, 5, 20, 50].map((n) => n * GIB);
const EXPIRY_DAYS = [1, 7, 30];
const NONE = 'none';
const NEVER = 'never';
const KEEP = 'keep';
const DEFAULT_SIZE = String(20 * GIB);
const DEFAULT_EXPIRY = '30';

const status = ref<PolicyStatus | null>(null);
const loading = ref(false);
const loadError = ref<string | null>(null);
const busy = ref(false);
const actionError = ref<string | null>(null);

// The options as the page shows them. While auto-approve is on, changing one
// asks the engine at once; while it is off they are what turning it on uses.
const allowUserData = ref(false);
const allowNative = ref(false);
const maxChoice = ref(DEFAULT_SIZE);
const expiryChoice = ref(DEFAULT_EXPIRY);

// A change that turns auto-approve on or widens it, waiting for the code.
const pending = ref<{ settings: PolicySettings; proposal: PolicyProposal } | null>(null);
const code = ref('');
const submitting = ref(false);
const codeError = ref<string | null>(null);
const attemptsLeft = ref(3);
const locked = ref(false);

const stored = computed(() => status.value?.policy ?? null);
const isOn = computed(() => status.value?.state === 'on');
const storedExpiry = computed(() => (isOn.value ? (stored.value?.expires_at ?? null) : null));
const optionsDisabled = computed(() => busy.value || pending.value !== null);

const sizeOptions = computed(() => {
  const bytes = new Set(SIZE_PRESETS);
  const max = stored.value?.max_bytes;
  if (max != null) bytes.add(max);
  return [
    { value: NONE, label: t('settings.autoApprove.size.none') },
    ...[...bytes]
      .sort((a, b) => a - b)
      .map((b) => ({ value: String(b), label: formatSize(b) })),
  ];
});

const expiryOptions = computed(() => {
  const list: { value: string; label: string }[] = [];
  if (storedExpiry.value != null) {
    list.push({
      value: KEEP,
      label: t('settings.autoApprove.expiry.until', { when: formatTime(storedExpiry.value) }),
    });
  }
  list.push({ value: NEVER, label: t('settings.autoApprove.expiry.never') });
  for (const d of EXPIRY_DAYS) {
    list.push({ value: String(d), label: tp('settings.autoApprove.expiry.days', d, { n: d }) });
  }
  return list;
});

function syncDraft(): void {
  const p = stored.value;
  if (!p) {
    allowUserData.value = false;
    allowNative.value = false;
    maxChoice.value = DEFAULT_SIZE;
    expiryChoice.value = DEFAULT_EXPIRY;
    return;
  }
  allowUserData.value = p.allow_user_data ?? false;
  allowNative.value = p.allow_native_commands ?? false;
  maxChoice.value = p.max_bytes == null ? NONE : String(p.max_bytes);
  if (isOn.value) expiryChoice.value = p.expires_at == null ? NEVER : KEEP;
  else expiryChoice.value = DEFAULT_EXPIRY;
}

function build(enabled: boolean): PolicySettings {
  let expires_at: number | null = null;
  if (expiryChoice.value === KEEP) expires_at = storedExpiry.value;
  else if (expiryChoice.value !== NEVER) expires_at = Date.now() + Number(expiryChoice.value) * DAY_MS;
  return {
    enabled,
    allow_user_data: allowUserData.value,
    allow_native_commands: allowNative.value,
    max_bytes: maxChoice.value === NONE ? null : Number(maxChoice.value),
    expires_at,
  };
}

async function refreshAttempts(): Promise<void> {
  try {
    const a = await approvalStatus(POLICY_ATTEMPTS_KEY);
    attemptsLeft.value = a.attempts_left;
    locked.value = a.locked;
  } catch {
    /* keep the previous counter */
  }
}

async function load(): Promise<void> {
  loading.value = true;
  loadError.value = null;
  try {
    status.value = await getPolicy();
    syncDraft();
    await refreshAttempts();
  } catch (err) {
    loadError.value = formatApiError(err, t('settings.autoApprove.loadFailed'));
  } finally {
    loading.value = false;
  }
}

onMounted(load);

function resetPending(): void {
  pending.value = null;
  code.value = '';
  codeError.value = null;
}

/** Asks the engine about `settings`: a widening waits for the code, anything else is stored now. */
async function request(settings: PolicySettings): Promise<void> {
  busy.value = true;
  actionError.value = null;
  try {
    const proposal = await proposePolicy(settings);
    if (proposal.widens) {
      await refreshAttempts();
      pending.value = { settings, proposal };
      code.value = '';
      codeError.value = null;
    } else {
      status.value = await setPolicy(settings, '');
      syncDraft();
    }
  } catch (err) {
    actionError.value = formatApiError(err, t('settings.autoApprove.failed'));
    syncDraft();
  } finally {
    busy.value = false;
  }
}

async function onSwitch(value: boolean): Promise<void> {
  if (value) {
    await request(build(true));
    return;
  }
  busy.value = true;
  actionError.value = null;
  try {
    status.value = await turnOffPolicy();
    syncDraft();
  } catch (err) {
    actionError.value = formatApiError(err, t('settings.autoApprove.failed'));
  } finally {
    busy.value = false;
  }
}

async function onOptionChange(): Promise<void> {
  if (isOn.value) await request(build(true));
}

async function confirm(): Promise<void> {
  const p = pending.value;
  if (!p || locked.value || submitting.value || code.value.length !== 4) return;
  submitting.value = true;
  codeError.value = null;
  try {
    status.value = await setPolicy(p.settings, code.value);
    resetPending();
    syncDraft();
  } catch (err) {
    code.value = '';
    // The backend owns the attempt counter; ask it instead of counting here.
    await refreshAttempts();
    if (locked.value) {
      codeError.value = t('settings.autoApprove.code.locked');
    } else if (isErrorView(err) && err.code === 'approval_denied') {
      codeError.value = tp('approve.wrongCode', attemptsLeft.value, { left: attemptsLeft.value });
    } else {
      codeError.value = formatApiError(err, t('settings.autoApprove.failed'));
    }
  } finally {
    submitting.value = false;
  }
}

function cancel(): void {
  resetPending();
  syncDraft();
}

const codeTexts = computed(() => ({
  shown: t('settings.autoApprove.code.shown'),
  help: t('settings.autoApprove.code.help'),
  submit: t('settings.autoApprove.code.submit'),
  submitting: t('settings.autoApprove.code.submitting'),
  lockedTitle: t('settings.autoApprove.code.lockedTitle'),
  lockedNext: t('settings.autoApprove.code.lockedNext'),
}));

const stateTone = computed(() => (isOn.value ? 'ok' : status.value?.state === 'off' ? 'neutral' : 'pending'));
</script>

<template>
  <!-- System Settings style: the switch, options and pop-up menus are rows of
       one grouped box, label on the left and control on the right. -->
  <Card
    :title="t('settings.autoApprove.title')"
    :subtitle="t('settings.autoApprove.subtitle')"
    flush
    data-section="auto-approve"
  >
    <div v-if="(loading && !status) || loadError" class="p-card">
      <StateBlock v-if="loading && !status" kind="loading" :message="t('settings.loading')" />
      <StateBlock
        v-else
        kind="error"
        :title="t('settings.errorTitle')"
        :message="loadError ?? ''"
        :retry-label="t('settings.retry')"
        @retry="load"
      />
    </div>

    <div v-else-if="status" class="flex flex-col divide-y divide-line">
      <div class="flex items-center justify-between gap-4 px-card py-3">
        <div class="min-w-0">
          <div class="flex items-center gap-2">
            <span class="text-body font-medium text-text">{{ t('settings.autoApprove.switchLabel') }}</span>
            <Badge :tone="stateTone" data-testid="policy-state">{{
              t(`settings.autoApprove.state.${status.state}`)
            }}</Badge>
          </div>
          <p class="mt-0.5 text-caption text-muted" data-testid="policy-message">{{ status.message }}</p>
        </div>
        <Switch
          :model-value="isOn"
          :label="t('settings.autoApprove.switchLabel')"
          :disabled="busy || pending !== null"
          data-testid="policy-switch"
          @update:model-value="onSwitch"
        />
      </div>

      <div v-if="actionError" class="px-card py-3">
        <p
          role="alert"
          data-testid="policy-error"
          class="rounded-control border border-danger-line bg-danger-soft px-3 py-2 text-body text-danger"
        >
          {{ actionError }}
        </p>
      </div>

      <!-- Options -->
      <div class="flex flex-col divide-y divide-line" data-part="options">
        <label class="flex items-start gap-3 px-card py-3">
          <input
            v-model="allowUserData"
            type="checkbox"
            data-testid="opt-user-data"
            class="mt-0.5"
            :disabled="optionsDisabled"
            @change="onOptionChange"
          />
          <span>
            <span class="block text-body text-text">{{ t('settings.autoApprove.userData.label') }}</span>
            <span class="block text-caption text-muted">{{ t('settings.autoApprove.userData.hint') }}</span>
          </span>
        </label>
        <label class="flex items-start gap-3 px-card py-3">
          <input
            v-model="allowNative"
            type="checkbox"
            data-testid="opt-native"
            class="mt-0.5"
            :disabled="optionsDisabled"
            @change="onOptionChange"
          />
          <span>
            <span class="block text-body text-text">{{ t('settings.autoApprove.native.label') }}</span>
            <span class="block text-caption text-muted">{{ t('settings.autoApprove.native.hint') }}</span>
          </span>
        </label>
        <label class="flex items-center justify-between gap-4 px-card py-3">
          <span class="min-w-0">
            <span class="block text-body text-text">{{ t('settings.autoApprove.size.label') }}</span>
            <span class="block text-caption text-muted">{{ t('settings.autoApprove.size.hint') }}</span>
          </span>
          <select
            v-model="maxChoice"
            data-testid="opt-max"
            class="kx-select shrink-0 disabled:opacity-50"
            :disabled="optionsDisabled"
            @change="onOptionChange"
          >
            <option v-for="o in sizeOptions" :key="o.value" :value="o.value">{{ o.label }}</option>
          </select>
        </label>
        <label class="flex items-center justify-between gap-4 px-card py-3">
          <span class="min-w-0">
            <span class="block text-body text-text">{{ t('settings.autoApprove.expiry.label') }}</span>
            <span class="block text-caption text-muted">{{ t('settings.autoApprove.expiry.hint') }}</span>
          </span>
          <select
            v-model="expiryChoice"
            data-testid="opt-expiry"
            class="kx-select shrink-0 disabled:opacity-50"
            :disabled="optionsDisabled"
            @change="onOptionChange"
          >
            <option v-for="o in expiryOptions" :key="o.value" :value="o.value">{{ o.label }}</option>
          </select>
        </label>
      </div>

      <!-- Code entry: turning on or widening -->
      <div v-if="pending" class="bg-surface-2 p-card" data-testid="policy-code-panel">
        <CodeEntry
          v-model="code"
          :shown-code="pending.proposal.code"
          :disabled="locked || submitting"
          :submitting="submitting"
          :attempts-left="attemptsLeft"
          :locked="locked"
          :error="codeError"
          :texts="codeTexts"
          @submit="confirm"
        />
        <div class="mt-3 flex justify-center">
          <Button variant="ghost" :disabled="submitting" data-testid="policy-cancel" @click="cancel">
            {{ t('settings.autoApprove.code.cancel') }}
          </Button>
        </div>
      </div>

      <!-- What it does -->
      <div class="grid gap-4 px-card py-4 sm:grid-cols-2" data-part="explain">
        <div>
          <h3 class="text-body font-semibold text-text">{{ t('settings.autoApprove.explain.doesTitle') }}</h3>
          <p class="mt-1 text-body text-muted">{{ t('settings.autoApprove.explain.does') }}</p>
        </div>
        <div>
          <h3 class="text-body font-semibold text-text">{{ t('settings.autoApprove.explain.asksTitle') }}</h3>
          <ul class="mt-1 list-disc space-y-1 pl-5 text-body text-muted">
            <li>{{ t('settings.autoApprove.explain.asksUserData') }}</li>
            <li>{{ t('settings.autoApprove.explain.asksNative') }}</li>
            <li>{{ t('settings.autoApprove.explain.asksSize') }}</li>
            <li>{{ t('settings.autoApprove.explain.asksProtected') }}</li>
          </ul>
        </div>
        <p class="text-caption text-muted sm:col-span-2">{{ t('settings.autoApprove.explain.safety') }}</p>
      </div>
    </div>
  </Card>
</template>
