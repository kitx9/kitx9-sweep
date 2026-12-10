<script setup lang="ts">
import { Icon, type IconName } from '../icons';

defineProps<{
  title: string;
  body?: string;
  /** An icon of the app's set, drawn in one colour. */
  icon?: IconName;
}>();
</script>

<template>
  <div
    data-state="empty"
    class="flex flex-col items-center justify-center gap-2 px-6 py-12 text-center"
  >
    <Icon v-if="icon" :name="icon" :size="24" class="mb-1 text-subtle" />
    <p class="text-section font-medium text-text">{{ title }}</p>
    <p v-if="body" class="max-w-md text-body text-muted">{{ body }}</p>
    <div v-if="$slots.action" class="mt-3">
      <slot name="action" />
    </div>
  </div>
</template>
