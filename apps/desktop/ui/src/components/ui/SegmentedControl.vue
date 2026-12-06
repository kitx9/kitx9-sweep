<script setup lang="ts" generic="T extends string">
import { nextTick, ref } from 'vue';
import type { SegmentedOption } from './types';

const props = defineProps<{
  options: SegmentedOption<T>[];
  modelValue: T;
  /** Name of the whole group, read out by screen readers. */
  label: string;
}>();

const emit = defineEmits<{ 'update:modelValue': [value: T] }>();

const buttons = ref<HTMLButtonElement[]>([]);

function select(value: T): void {
  if (value !== props.modelValue) {
    emit('update:modelValue', value);
  }
}

// Arrow keys move the selection, as in a native radio group.
async function onKeydown(event: KeyboardEvent, index: number): Promise<void> {
  const step = event.key === 'ArrowRight' || event.key === 'ArrowDown' ? 1 : event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? -1 : 0;
  if (step === 0) {
    return;
  }
  event.preventDefault();
  const next = (index + step + props.options.length) % props.options.length;
  select(props.options[next].value);
  await nextTick();
  buttons.value[next]?.focus();
}
</script>

<template>
  <div
    role="radiogroup"
    :aria-label="label"
    class="inline-flex items-center gap-0.5 rounded-control border border-line bg-surface-2 p-0.5"
  >
    <button
      v-for="(option, index) in options"
      :key="option.value"
      ref="buttons"
      type="button"
      role="radio"
      :aria-checked="option.value === modelValue"
      :aria-label="option.ariaLabel"
      :title="option.ariaLabel"
      :tabindex="option.value === modelValue ? 0 : -1"
      :data-value="option.value"
      class="inline-flex h-6 items-center gap-1.5 rounded-[4px] px-2 text-caption font-medium transition-colors"
      :class="
        option.value === modelValue
          ? 'bg-surface text-text shadow-card'
          : 'text-muted hover:text-text'
      "
      @click="select(option.value)"
      @keydown="onKeydown($event, index)"
    >
      <component
        :is="option.icon"
        v-if="option.icon"
        class="size-3.5"
        :stroke-width="1.75"
        aria-hidden="true"
      />
      <span>{{ option.label }}</span>
    </button>
  </div>
</template>
