<script setup lang="ts">
import { computed } from 'vue';
import type { StatTone } from './types';

const props = withDefaults(
  defineProps<{
    label: string;
    /** Already formatted by the caller (keep `~` on estimates). */
    value: string;
    hint?: string;
    /** Colours the value only: `pending` for trash, `danger` for errors. */
    tone?: StatTone;
  }>(),
  { hint: undefined, tone: 'default' },
);

const VALUE: Record<StatTone, string> = {
  default: 'text-text',
  accent: 'text-accent',
  pending: 'text-pending',
  danger: 'text-danger',
};
const valueClass = computed(() => VALUE[props.tone]);
</script>

<template>
  <div
    :data-tone="tone"
    class="flex min-w-0 flex-col gap-1 rounded-card border border-line bg-surface p-card shadow-card"
  >
    <p class="truncate text-caption text-muted" data-part="label">{{ label }}</p>
    <p class="text-figure font-semibold tabular-nums" :class="valueClass" data-part="value">
      {{ value }}
    </p>
    <p v-if="hint" class="text-caption text-subtle" data-part="hint">{{ hint }}</p>
    <div v-if="$slots.action" class="mt-2">
      <slot name="action" />
    </div>
  </div>
</template>
