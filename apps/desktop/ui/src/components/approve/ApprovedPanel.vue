<script setup lang="ts">
import { CircleCheck } from 'lucide-vue-next';
import type { ApplyReport, Approval } from '../../api/types.gen';
import { formatTime } from '../../format';
import { t } from '../../i18n';
import { formatSize } from '../../format';
import Button from '../ui/Button.vue';
import Card from '../ui/Card.vue';

defineProps<{
  approval: Approval | null;
  report: ApplyReport | null;
  applying: boolean;
  applyError: string | null;
}>();
const emit = defineEmits<{ apply: [] }>();
</script>

<template>
  <Card data-testid="approved">
    <div class="flex items-center gap-2 text-ok">
      <CircleCheck :size="20" aria-hidden="true" />
      <h2 class="text-section font-semibold">
        {{ report ? t('approve.reportTitle') : t('approve.approvedTitle') }}
      </h2>
    </div>
    <p v-if="approval" class="mt-2 text-body text-muted">
      {{ t('approve.approvedBy', { by: approval.by, when: formatTime(approval.at) }) }}
    </p>
    <p class="mt-1 text-body text-muted">{{ t('approve.agentCanApply') }}</p>

    <div v-if="report" data-testid="report" class="mt-4 rounded-control bg-surface-2 p-4">
      <dl class="grid grid-cols-2 gap-3 text-body sm:grid-cols-4">
        <div>
          <dt class="text-caption text-muted">{{ t('approve.freedNow') }}</dt>
          <dd class="tabular-nums text-text">{{ formatSize(report.freed_now) }}</dd>
        </div>
        <div>
          <dt class="text-caption text-muted">{{ t('approve.pendingTrash') }}</dt>
          <dd class="tabular-nums text-pending">{{ formatSize(report.pending_trash) }}</dd>
        </div>
        <div>
          <dt class="text-caption text-muted">{{ t('approve.skipped') }}</dt>
          <dd class="tabular-nums text-text">{{ report.skipped.length }}</dd>
        </div>
        <div>
          <dt class="text-caption text-muted">{{ t('approve.runId') }}</dt>
          <dd class="font-mono text-text">{{ report.run_id }}</dd>
        </div>
      </dl>
      <router-link to="/advanced/runs" class="mt-3 inline-block text-body text-accent underline">
        {{ t('approve.viewRuns') }}
      </router-link>
    </div>

    <template v-else>
      <p class="mt-4 rounded-control border border-line bg-surface-2 px-4 py-3 text-body text-muted">
        {{ t('approve.applyWhat') }}
      </p>
      <div
        v-if="applyError"
        role="alert"
        class="mt-3 rounded-control border border-danger bg-danger-soft px-3 py-2 text-body text-danger"
      >
        {{ applyError }}
      </div>
      <div class="mt-4">
        <Button variant="primary" :loading="applying" :disabled="applying" @click="emit('apply')">
          {{ applying ? t('approve.applying') : t('approve.applyNow') }}
        </Button>
      </div>
    </template>
  </Card>
</template>
