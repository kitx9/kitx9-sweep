<script setup lang="ts">
import type { PermissionHealth } from '../../composables/useHealth';
import { t } from '../../i18n';

defineProps<{
  status: PermissionHealth;
}>();

const DOT: Record<PermissionHealth, string> = {
  ok: 'bg-ok-solid',
  missing: 'bg-danger-solid',
  unknown: 'border border-subtle bg-transparent',
};
</script>

<template>
  <div class="flex min-w-0 items-start gap-2 text-caption text-muted" :data-status="status">
    <span class="mt-1 size-2 shrink-0 rounded-full" :class="DOT[status]" aria-hidden="true" />
    <span>{{ t(`health.${status}`) }}</span>
  </div>
</template>
