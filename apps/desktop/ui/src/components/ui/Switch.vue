<script setup lang="ts">
defineProps<{
  modelValue: boolean;
  /** Accessible name; the visible label sits next to the switch. */
  label: string;
  disabled?: boolean;
}>();
const emit = defineEmits<{ 'update:modelValue': [value: boolean] }>();
</script>

<template>
  <button
    type="button"
    role="switch"
    :aria-checked="modelValue"
    :aria-label="label"
    :disabled="disabled"
    class="relative inline-flex h-6 w-10 shrink-0 items-center rounded-full border transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-accent-soft disabled:opacity-50"
    :class="modelValue ? 'border-transparent bg-accent' : 'border-line-strong bg-surface-3'"
    @click="emit('update:modelValue', !modelValue)"
  >
    <span
      class="inline-block size-[1.125rem] rounded-full border border-line-strong bg-white shadow-sm transition-transform"
      :class="modelValue ? 'translate-x-[1.125rem]' : 'translate-x-0.5'"
    />
  </button>
</template>
