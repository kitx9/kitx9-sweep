<script setup lang="ts">
import { CircleAlert, CircleCheck, CircleX } from 'lucide-vue-next';
import { computed } from 'vue';
import type { Doctor } from '../../api/system';
import { t } from '../../i18n';
import Badge from '../ui/Badge.vue';

type Check = Doctor['checks'][number];
const props = defineProps<{ check: Check }>();

const icon = computed(() =>
  props.check.status === 'ok' ? CircleCheck : props.check.status === 'warn' ? CircleAlert : CircleX,
);
const tone = computed(() =>
  props.check.status === 'ok' ? 'ok' : props.check.status === 'warn' ? 'pending' : 'danger',
);
const iconClass = computed(() =>
  props.check.status === 'ok' ? 'text-ok' : props.check.status === 'warn' ? 'text-pending' : 'text-danger',
);
</script>

<template>
  <article
    class="flex gap-3 rounded-card border border-line bg-surface p-4 shadow-sm"
    :data-status="check.status"
    data-testid="doctor-check"
  >
    <component :is="icon" class="mt-0.5 h-5 w-5 shrink-0" :class="iconClass" aria-hidden="true" />
    <div class="min-w-0 flex-1">
      <div class="flex flex-wrap items-center gap-2">
        <h2 class="text-sm font-medium text-text">{{ t(`doctor.check.${check.code}`) }}</h2>
        <Badge :tone="tone">{{ t(`doctor.status.${check.status}`) }}</Badge>
      </div>
      <p class="mt-1 text-sm text-muted">{{ check.message }}</p>
      <div
        v-if="check.remediation && check.status !== 'ok'"
        class="mt-3 rounded-control bg-surface-2 px-3 py-2"
        data-testid="doctor-remediation"
      >
        <div class="text-xs font-medium text-text">{{ t('doctor.howToFix') }}</div>
        <p class="mt-1 text-sm text-muted">{{ check.remediation }}</p>
      </div>
    </div>
  </article>
</template>
