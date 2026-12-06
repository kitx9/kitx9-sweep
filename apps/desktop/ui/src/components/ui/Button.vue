<script setup lang="ts">
import { LoaderCircle } from 'lucide-vue-next';
import { computed } from 'vue';
import type { ButtonSize, ButtonVariant } from './types';

const props = withDefaults(
  defineProps<{
    /** `primary` at most once per screen; `danger` only for destructive actions. */
    variant?: ButtonVariant;
    size?: ButtonSize;
    type?: 'button' | 'submit' | 'reset';
    disabled?: boolean;
    /** Shows a spinner and blocks clicks while an action runs. */
    loading?: boolean;
  }>(),
  { variant: 'secondary', size: 'md', type: 'button', disabled: false, loading: false },
);

const emit = defineEmits<{ click: [event: MouseEvent] }>();

const VARIANTS: Record<ButtonVariant, string> = {
  primary: 'border-transparent bg-accent text-accent-fg hover:bg-accent-hover',
  secondary: 'border-line bg-surface text-text hover:bg-surface-2',
  danger: 'border-transparent bg-danger-solid text-danger-fg hover:bg-danger-hover',
  ghost: 'border-transparent bg-transparent text-muted hover:bg-surface-2 hover:text-text',
};

const SIZES: Record<ButtonSize, string> = {
  sm: 'h-7 gap-1.5 px-2.5 text-caption',
  md: 'h-8 gap-2 px-3.5 text-body',
};

const classes = computed(() => [VARIANTS[props.variant], SIZES[props.size]]);
const inactive = computed(() => props.disabled || props.loading);

function onClick(event: MouseEvent): void {
  if (!inactive.value) {
    emit('click', event);
  }
}
</script>

<template>
  <button
    :type="type"
    :disabled="inactive"
    :aria-busy="loading ? 'true' : undefined"
    :data-variant="variant"
    class="inline-flex shrink-0 items-center justify-center rounded-control border font-medium whitespace-nowrap transition-colors disabled:cursor-not-allowed disabled:opacity-50"
    :class="classes"
    @click="onClick"
  >
    <LoaderCircle
      v-if="loading"
      class="size-3.5 animate-spin motion-reduce:animate-none"
      :stroke-width="2"
      aria-hidden="true"
    />
    <slot />
  </button>
</template>
