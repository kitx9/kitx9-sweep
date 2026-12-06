<script setup lang="ts">
import { toolbarActions } from '../../composables/useToolbar';

defineProps<{
  title: string;
  subtitle?: string;
}>();
</script>

<template>
  <!-- Inside the app shell the window toolbar already names the page, so only
       the subtitle stays here and the actions move up into the toolbar. A page
       mounted on its own (tests) keeps its title and actions inline. -->
  <div v-if="toolbarActions" class="min-w-0" data-part="page-header">
    <p v-if="subtitle" class="max-w-2xl text-body text-muted">{{ subtitle }}</p>
    <Teleport v-if="$slots.actions" :to="toolbarActions">
      <slot name="actions" />
    </Teleport>
  </div>
  <div v-else class="flex flex-wrap items-start justify-between gap-4" data-part="page-header">
    <div class="min-w-0">
      <h1 class="text-title font-semibold text-text">{{ title }}</h1>
      <p v-if="subtitle" class="mt-1 max-w-2xl text-body text-muted">{{ subtitle }}</p>
    </div>
    <div v-if="$slots.actions" class="flex shrink-0 flex-wrap items-center gap-2">
      <slot name="actions" />
    </div>
  </div>
</template>
