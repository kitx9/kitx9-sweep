<script setup lang="ts" generic="T extends string">
import { nextTick, ref } from 'vue';
import type { SegmentedOption } from './types';

const props = withDefaults(
  defineProps<{
    options: SegmentedOption<T>[];
    modelValue: T;
    /** Name of the whole group, read out by screen readers. */
    label: string;
    /** Show only each option's icon; its label becomes the tooltip and the accessible name. */
    iconOnly?: boolean;
  }>(),
  { iconOnly: false },
);

const emit = defineEmits<{ 'update:modelValue': [value: T] }>();

const buttons = ref<HTMLButtonElement[]>([]);

function select(value: T): void {
  if (value !== props.modelValue) {
    emit('update:modelValue', value);
  }
}

function nameOf(option: SegmentedOption<T>): string | undefined {
  return option.ariaLabel ?? (props.iconOnly ? option.label : undefined);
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
    class="inline-flex items-center gap-px rounded-[7px] bg-surface-3 p-0.5 select-none"
  >
    <button
      v-for="(option, index) in options"
      :key="option.value"
      ref="buttons"
      type="button"
      role="radio"
      :aria-checked="option.value === modelValue"
      :aria-label="nameOf(option)"
      :title="nameOf(option)"
      :tabindex="option.value === modelValue ? 0 : -1"
      :data-value="option.value"
      class="inline-flex h-[22px] items-center justify-center gap-1.5 rounded-[5px] text-caption font-medium transition-[background-color,color,box-shadow] duration-150 ease-native"
      :class="[
        iconOnly ? 'w-7' : 'px-2.5',
        option.value === modelValue
          ? 'bg-control text-text shadow-control'
          : 'text-muted hover:text-text',
      ]"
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
      <span v-if="!iconOnly">{{ option.label }}</span>
    </button>
  </div>
</template>
