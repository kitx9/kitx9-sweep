<script setup lang="ts">
withDefaults(
  defineProps<{
    /** Section heading inside the card; leave empty for a bare card. */
    title?: string;
    subtitle?: string;
    /** Drop the body padding (tables that run edge to edge). */
    flush?: boolean;
  }>(),
  { title: undefined, subtitle: undefined, flush: false },
);
</script>

<template>
  <component
    :is="title ? 'section' : 'div'"
    class="min-w-0 rounded-card border border-line bg-surface shadow-card"
  >
    <header
      v-if="title || $slots.actions"
      class="flex items-start justify-between gap-3 border-b border-line px-card py-3.5"
    >
      <div class="min-w-0">
        <h2 v-if="title" class="text-section font-semibold text-text">{{ title }}</h2>
        <p v-if="subtitle" class="mt-0.5 text-caption text-muted">{{ subtitle }}</p>
      </div>
      <div v-if="$slots.actions" class="flex shrink-0 items-center gap-2">
        <slot name="actions" />
      </div>
    </header>
    <div :class="flush ? '' : 'p-card'">
      <slot />
    </div>
  </component>
</template>
