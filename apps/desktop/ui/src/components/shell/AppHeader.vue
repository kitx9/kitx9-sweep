<script setup lang="ts">
import ThemeControl from './ThemeControl.vue';

defineProps<{
  title: string;
  /** Sidebar group of the page, shown before the title. */
  group?: string;
}>();
</script>

<template>
  <header
    class="flex h-header shrink-0 items-center justify-between gap-4 border-b border-line bg-surface px-page"
  >
    <p class="flex min-w-0 items-center gap-2 truncate text-body" data-testid="page-title">
      <template v-if="group">
        <span class="text-subtle">{{ group }}</span>
        <span class="text-subtle" aria-hidden="true">/</span>
      </template>
      <span class="font-medium text-text">{{ title }}</span>
    </p>
    <ThemeControl />
  </header>
</template>
