<script setup lang="ts">
withDefaults(
  defineProps<{
    /** Section heading above the box; leave empty for a bare box. */
    title?: string;
    subtitle?: string;
    /** Drop the body padding (lists and tables that run edge to edge). */
    flush?: boolean;
  }>(),
  { title: undefined, subtitle: undefined, flush: false },
);
</script>

<template>
  <!-- An inset grouped box: the heading and its actions sit above a rounded
       box with a hairline edge. -->
  <component :is="title ? 'section' : 'div'" class="flex min-w-0 flex-col gap-1.5">
    <header
      v-if="title || $slots.actions"
      class="flex items-end justify-between gap-3 px-1"
    >
      <div class="min-w-0">
        <h2 v-if="title" class="text-body font-semibold text-text">{{ title }}</h2>
        <p v-if="subtitle" class="mt-0.5 text-caption text-muted">{{ subtitle }}</p>
      </div>
      <div v-if="$slots.actions" class="flex shrink-0 items-center gap-2 text-body">
        <slot name="actions" />
      </div>
    </header>
    <div
      class="min-w-0 rounded-card border border-line bg-surface shadow-card"
      :class="flush ? 'overflow-hidden' : 'p-card'"
    >
      <slot />
    </div>
  </component>
</template>
