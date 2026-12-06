<script setup lang="ts">
import { CircleAlert, CircleCheck, CircleX } from 'lucide-vue-next';
import { computed, onMounted, ref } from 'vue';
import { RouterLink, useRouter } from 'vue-router';
import { formatApiError } from '../api/errors';
import { getPolicy, type PolicyStatus } from '../api/policy';
import { getDoctor, getOverview, type Doctor, type Overview } from '../api/system';
import type { DoctorCheckStatus } from '../api/types.gen';
import StateBlock from '../components/StateBlock.vue';
import Badge from '../components/ui/Badge.vue';
import Button from '../components/ui/Button.vue';
import Card from '../components/ui/Card.vue';
import EmptyState from '../components/ui/EmptyState.vue';
import PageHeader from '../components/ui/PageHeader.vue';
import SegmentedBar from '../components/ui/SegmentedBar.vue';
import StatTile from '../components/ui/StatTile.vue';
import { formatTime } from '../format';
import { formatBytes, t, tp } from '../i18n';

const MINUTE_MS = 60_000;
const HOUR_MS = 3_600_000;
const DAY_MS = 86_400_000;

const router = useRouter();

const overview = ref<Overview | null>(null);
const doctor = ref<Doctor | null>(null);
const doctorFailed = ref(false);
// Secondary, like the health list: a failing read leaves the tile out.
const policy = ref<PolicyStatus | null>(null);
const loading = ref(false);
const error = ref<string | null>(null);

async function load(): Promise<void> {
  loading.value = true;
  error.value = null;
  try {
    overview.value = await getOverview();
  } catch (e) {
    error.value = formatApiError(e, t('error.unknown'));
    overview.value = null;
    loading.value = false;
    return;
  }
  // Health is secondary: a failing doctor must not hide the numbers above it.
  try {
    doctor.value = await getDoctor();
    doctorFailed.value = false;
  } catch {
    doctor.value = null;
    doctorFailed.value = true;
  }
  try {
    policy.value = await getPolicy();
  } catch {
    policy.value = null;
  }
  loading.value = false;
}

onMounted(() => {
  void load();
});

const scan = computed(() => overview.value?.latest_scan ?? null);
const volume = computed(() => overview.value?.home_volume ?? null);

function sized(bytes: number, estimate: boolean): string {
  return `${estimate ? '~' : ''}${formatBytes(bytes)}`;
}

const reclaimableText = computed(() =>
  scan.value ? sized(scan.value.totals.bytes_reclaimable, scan.value.totals.estimate) : null,
);

const segments = computed(() => {
  const v = volume.value;
  const o = overview.value;
  if (!v || !o) {
    return [];
  }
  const reclaimable = scan.value ? scan.value.totals.bytes_reclaimable : 0;
  const pending = o.pending_trash_bytes;
  const used = Math.max(0, v.total_bytes - v.free_bytes);
  // Reclaimable items and trashed bytes both sit inside the used space.
  const other = Math.max(0, used - reclaimable - pending);
  const list: {
    key: string;
    label: string;
    bytes: number;
    tone: 'muted' | 'accent' | 'pending' | 'free';
  }[] = [{ key: 'other', label: t('home.disk.other'), bytes: other, tone: 'muted' }];
  if (scan.value) {
    list.push({
      key: 'reclaimable',
      label: t('home.disk.reclaimable'),
      bytes: reclaimable,
      tone: 'accent',
    });
  }
  list.push(
    { key: 'pending', label: t('home.disk.pending'), bytes: pending, tone: 'pending' },
    { key: 'free', label: t('home.disk.free'), bytes: v.free_bytes, tone: 'free' },
  );
  return list;
});

function relativePast(ms: number, nowMs: number = Date.now()): string {
  const ago = Math.max(0, nowMs - ms);
  if (ago < MINUTE_MS) {
    return t('home.relative.justNow');
  }
  if (ago < HOUR_MS) {
    return t('home.relative.minutesAgo', { n: Math.floor(ago / MINUTE_MS) });
  }
  if (ago < DAY_MS) {
    return t('home.relative.hoursAgo', { n: Math.floor(ago / HOUR_MS) });
  }
  return t('home.relative.daysAgo', { n: Math.floor(ago / DAY_MS) });
}

const lastScanText = computed(() =>
  scan.value ? relativePast(scan.value.created_at) : t('home.tiles.never'),
);
const lastScanHint = computed(() =>
  scan.value
    ? tp('home.tiles.lastScanHint', scan.value.totals.items, {
        time: formatTime(scan.value.created_at),
        items: scan.value.totals.items,
      })
    : t('home.tiles.neverHint'),
);

const waiting = computed(() => overview.value?.plans_waiting_for_approval ?? 0);

function statusIcon(status: DoctorCheckStatus) {
  return status === 'ok' ? CircleCheck : status === 'warn' ? CircleAlert : CircleX;
}

function checkName(code: string): string {
  return t(`home.health.check.${code}`);
}

const runs = computed(() => overview.value?.recent_runs ?? []);

function goScan(): void {
  void router.push('/scan');
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-6 overflow-y-auto p-page" data-page="home">
    <PageHeader :title="t('home.title')" :subtitle="t('home.subtitle')">
      <template #actions>
        <Button variant="secondary" data-action="scan" @click="goScan">
          {{ t('home.scanButton') }}
        </Button>
      </template>
    </PageHeader>

    <StateBlock v-if="loading && !overview" kind="loading" :message="t('home.loading')" />
    <StateBlock
      v-else-if="error"
      kind="error"
      :title="t('home.errorTitle')"
      :message="error"
      :retry-label="t('home.retry')"
      @retry="load"
    />

    <template v-else-if="overview">
      <Card :title="t('home.disk.title')">
        <div class="flex flex-col gap-4" data-part="disk">
          <template v-if="scan">
            <div class="flex flex-col gap-1">
              <p class="text-figure font-semibold text-text" data-part="headline">
                {{ reclaimableText }}
              </p>
              <p class="text-muted" data-part="headline-sub">
                {{
                  volume
                    ? t('home.disk.foundOf', { free: formatBytes(volume.free_bytes) })
                    : t('home.disk.found')
                }}
              </p>
            </div>
          </template>
          <p v-else class="text-muted" data-part="no-scan">
            {{ t('home.disk.noScan') }}
            <RouterLink to="/scan" class="text-body text-accent hover:underline">{{
              t('home.disk.noScanAction')
            }}</RouterLink>
          </p>
          <SegmentedBar
            v-if="volume"
            :segments="segments"
            :total="volume.total_bytes"
            :label="t('home.disk.title')"
          />
          <p v-else class="text-muted" data-part="no-volume">{{ t('home.disk.noVolume') }}</p>
        </div>
      </Card>

      <div class="grid gap-4 md:grid-cols-2 lg:grid-cols-4" data-part="tiles">
        <StatTile
          data-tile="waiting"
          :label="t('home.tiles.waiting')"
          :value="String(waiting)"
          :hint="waiting > 0 ? t('home.tiles.waitingHint') : t('home.tiles.waitingNone')"
          :tone="waiting > 0 ? 'pending' : 'default'"
        >
          <template #action>
            <RouterLink v-if="waiting > 0" to="/approve" class="text-body text-accent hover:underline">
              {{ t('home.tiles.waitingAction') }}
            </RouterLink>
          </template>
        </StatTile>
        <StatTile
          data-tile="trash"
          :label="t('home.tiles.trash')"
          :value="formatBytes(overview.pending_trash_bytes)"
          :hint="t('home.tiles.trashHint')"
        >
          <template #action>
            <RouterLink to="/runs" class="text-body text-accent hover:underline">{{
              t('home.tiles.trashAction')
            }}</RouterLink>
          </template>
        </StatTile>
        <StatTile
          v-if="policy"
          data-tile="auto-approve"
          :label="t('home.autoApprove.label')"
          :value="t(`home.autoApprove.${policy.state}`)"
          :hint="policy.state === 'on' ? t('home.autoApprove.hintOn') : t('home.autoApprove.hintOff')"
        >
          <template #action>
            <RouterLink to="/settings" class="text-body text-accent hover:underline">{{
              t('home.autoApprove.action')
            }}</RouterLink>
          </template>
        </StatTile>
        <StatTile
          data-tile="scan"
          :label="t('home.tiles.lastScan')"
          :value="lastScanText"
          :hint="lastScanHint"
        />
      </div>

      <Card :title="t('home.health.title')" :flush="!doctorFailed">
        <template #actions>
          <RouterLink to="/doctor" class="text-body text-accent hover:underline">{{
            t('home.health.open')
          }}</RouterLink>
        </template>
        <p v-if="doctorFailed" class="text-muted" data-part="health-error">
          {{ t('home.health.unavailable') }}
        </p>
        <ul v-else-if="doctor" class="flex flex-col divide-y divide-line" data-part="health">
          <li
            v-for="check in doctor.checks"
            :key="check.code"
            class="flex items-start gap-3 px-card py-2.5"
            :data-check="check.code"
            :data-status="check.status"
          >
            <component
              :is="statusIcon(check.status)"
              class="mt-0.5 size-4 shrink-0"
              :class="
                check.status === 'ok'
                  ? 'text-ok'
                  : check.status === 'warn'
                    ? 'text-pending'
                    : 'text-danger'
              "
              :stroke-width="1.75"
              aria-hidden="true"
            />
            <div class="min-w-0">
              <p>
                <span class="font-medium">{{ checkName(check.code) }}</span>
                <span class="text-muted"> · {{ check.message }}</span>
              </p>
              <p v-if="check.remediation && check.status !== 'ok'" class="mt-0.5 text-caption text-muted" data-part="remediation">
                {{ check.remediation }}
              </p>
            </div>
          </li>
        </ul>
      </Card>

      <Card :title="t('home.runs.title')" :flush="runs.length > 0">
        <template #actions>
          <RouterLink to="/runs" class="text-body text-accent hover:underline">{{
            t('home.runs.open')
          }}</RouterLink>
        </template>
        <EmptyState
          v-if="runs.length === 0"
          :title="t('home.runs.emptyTitle')"
          :body="t('home.runs.emptyBody')"
        />
        <ul v-else class="flex flex-col divide-y divide-line" data-part="runs">
          <li
            v-for="run in runs"
            :key="run.id"
            class="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 px-card py-2.5 tabular-nums"
            data-part="run"
          >
            <span>{{ formatTime(run.started_at) }}</span>
            <span class="text-muted">{{ tp('home.runs.items', run.items, { n: run.items }) }}</span>
            <span class="text-muted" data-part="run-pending">
              {{ t('home.runs.pending', { size: formatBytes(run.pending_trash) }) }}
            </span>
            <Badge :tone="run.status === 'failed' ? 'danger' : run.status === 'completed' ? 'ok' : 'neutral'">{{
              t(`runs.status.${run.status}`)
            }}</Badge>
          </li>
        </ul>
      </Card>
    </template>
  </div>
</template>
