<script setup lang="ts">
import type { Component } from 'vue';

defineProps<{
  title: string;
  body?: string;
  /** A lucide icon component, drawn in one colour. */
  icon?: Component;
}>();
</script>

<template>
  <div
    data-state="empty"
    class="flex flex-col items-center justify-center gap-2 rounded-card border border-dashed border-line-strong px-6 py-14 text-center"
  >
    <component
      :is="icon"
      v-if="icon"
      class="mb-1 size-6 text-subtle"
      :stroke-width="1.5"
      aria-hidden="true"
    />
    <p class="text-section font-medium text-text">{{ title }}</p>
    <p v-if="body" class="max-w-md text-body text-muted">{{ body }}</p>
    <div v-if="$slots.action" class="mt-3">
      <slot name="action" />
    </div>
  </div>
</template>
