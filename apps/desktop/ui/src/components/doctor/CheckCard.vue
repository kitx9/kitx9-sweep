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
  <!-- One row of the grouped checks list. -->
  <article class="flex gap-3 px-card py-3" :data-status="check.status" data-testid="doctor-check">
    <component
      :is="icon"
      class="mt-px size-4 shrink-0"
      :class="iconClass"
      :stroke-width="1.75"
      aria-hidden="true"
    />
    <div class="min-w-0 flex-1">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <h2 class="text-body font-medium text-text">{{ t(`doctor.check.${check.code}`) }}</h2>
        <Badge :tone="tone">{{ t(`doctor.status.${check.status}`) }}</Badge>
      </div>
      <p class="mt-0.5 text-body text-muted">{{ check.message }}</p>
      <div
        v-if="check.remediation && check.status !== 'ok'"
        class="mt-2.5 rounded-control bg-surface-2 px-3 py-2"
        data-testid="doctor-remediation"
      >
        <div class="text-caption font-medium text-text">{{ t('doctor.howToFix') }}</div>
        <p class="mt-0.5 text-body text-muted">{{ check.remediation }}</p>
      </div>
    </div>
  </article>
</template>
