<script setup lang="ts">
defineProps<{
  title: string;
  /** Explains the group, in small print under its box. */
  footnote?: string;
}>();
</script>

<template>
  <!-- One group of the grouped form: a heading, a rounded box of rows and a
       footnote under it. -->
  <section class="flex min-w-0 flex-col">
    <h2 class="mx-1 mb-1.5 text-body font-semibold text-text">{{ title }}</h2>
    <div class="min-w-0 overflow-hidden rounded-card border border-line bg-surface shadow-card">
      <slot />
    </div>
    <div v-if="footnote || $slots.footnote" class="mx-1 mt-1.5 text-caption text-subtle">
      <slot name="footnote">{{ footnote }}</slot>
    </div>
  </section>
</template>
