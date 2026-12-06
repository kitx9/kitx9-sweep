<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { t, tp } from '../../i18n';
import Button from '../ui/Button.vue';

const LEN = 4;

const props = defineProps<{
  shownCode: string;
  modelValue: string;
  disabled: boolean;
  submitting: boolean;
  attemptsLeft: number;
  locked: boolean;
  error: string | null;
  /** Wording for other uses (the auto-approve switch); the plan wording by default. */
  texts?: {
    shown?: string;
    help?: string;
    submit?: string;
    submitting?: string;
    lockedTitle?: string;
    lockedNext?: string;
  };
}>();
const emit = defineEmits<{
  'update:modelValue': [value: string];
  submit: [];
}>();

const cells = ref<string[]>(pad(props.modelValue));
const inputs = ref<HTMLInputElement[]>([]);

function pad(value: string): string[] {
  return Array.from({ length: LEN }, (_, i) => value[i] ?? '');
}

// The parent clears the code after a wrong attempt.
watch(
  () => props.modelValue,
  (value) => {
    if (value !== cells.value.join('')) {
      cells.value = pad(value);
      if (value === '') void focusCell(0);
    }
  },
);

watch(
  () => props.disabled,
  (disabled) => {
    if (!disabled && cells.value.every((c) => c === '')) void focusCell(0);
  },
);

const complete = computed(() => cells.value.every((c) => c !== ''));

function commit() {
  emit('update:modelValue', cells.value.join(''));
}

async function focusCell(i: number) {
  await nextTick();
  inputs.value[i]?.focus();
  inputs.value[i]?.select();
}

function onInput(i: number, e: Event) {
  const el = e.target as HTMLInputElement;
  const typed = el.value.replace(/[^0-9a-zA-Z]/g, '').toUpperCase();
  // One character per box: keep the last one typed.
  const ch = typed.slice(-1);
  cells.value[i] = ch;
  el.value = ch;
  commit();
  if (ch && i < LEN - 1) void focusCell(i + 1);
}

function onKeydown(i: number, e: KeyboardEvent) {
  if (e.key === 'Backspace' && cells.value[i] === '' && i > 0) {
    e.preventDefault();
    cells.value[i - 1] = '';
    commit();
    void focusCell(i - 1);
  } else if (e.key === 'ArrowLeft' && i > 0) {
    e.preventDefault();
    void focusCell(i - 1);
  } else if (e.key === 'ArrowRight' && i < LEN - 1) {
    e.preventDefault();
    void focusCell(i + 1);
  }
}

function setRef(i: number, el: unknown) {
  if (el) inputs.value[i] = el as HTMLInputElement;
}
</script>

<template>
  <form class="flex flex-col items-center gap-5" @submit.prevent="complete && !disabled && emit('submit')">
    <div class="flex flex-col items-center gap-2">
      <span class="text-caption text-muted">{{ texts?.shown ?? t('approve.codeShown') }}</span>
      <div class="rounded-card border border-line bg-surface-2 px-8 py-4">
        <span
          data-testid="shown-code"
          class="select-none font-mono text-4xl font-semibold tracking-[0.5em] text-text"
          >{{ shownCode }}</span
        >
      </div>
    </div>
    <p class="max-w-md text-center text-body text-muted">{{ texts?.help ?? t('approve.codeHelp') }}</p>

    <div class="flex flex-col items-center gap-2">
      <span id="approve-code-label" class="text-body font-medium text-text">{{ t('approve.codeLabel') }}</span>
      <div class="flex gap-2" role="group" aria-labelledby="approve-code-label" data-testid="code-inputs">
        <input
          v-for="i in LEN"
          :key="i"
          :ref="(el) => setRef(i - 1, el)"
          :data-testid="`code-input-${i - 1}`"
          type="text"
          :value="cells[i - 1]"
          maxlength="2"
          size="1"
          inputmode="text"
          autocomplete="off"
          autocorrect="off"
          autocapitalize="characters"
          spellcheck="false"
          :aria-label="t('approve.codeChar', { n: i, total: LEN })"
          :disabled="disabled"
          class="h-12 w-11 rounded-control border bg-surface text-center font-mono text-xl uppercase text-text tabular-nums focus:border-accent focus:outline-none focus:ring-2 focus:ring-accent-soft disabled:opacity-50"
          :class="locked ? 'border-danger' : 'border-line'"
          @input="onInput(i - 1, $event)"
          @keydown="onKeydown(i - 1, $event)"
          @paste.prevent
          @drop.prevent
          @dragover.prevent
          @focus="($event.target as HTMLInputElement).select()"
        />
      </div>
      <p v-if="!locked" data-testid="attempts-left" class="text-caption text-muted tabular-nums">
        {{ tp('approve.attemptsLeft', attemptsLeft, { left: attemptsLeft }) }}
      </p>
    </div>

    <p
      v-if="error"
      role="alert"
      data-testid="code-error"
      class="text-body text-danger"
    >
      {{ error }}
    </p>
    <div
      v-if="locked"
      role="alert"
      data-testid="locked"
      class="w-full rounded-control border border-danger bg-danger-soft px-4 py-3 text-body text-danger"
    >
      <div class="font-semibold">{{ texts?.lockedTitle ?? t('approve.lockedTitle') }}</div>
      <p class="mt-1">{{ texts?.lockedNext ?? t('approve.lockedNext') }}</p>
    </div>

    <Button type="submit" variant="primary" :disabled="disabled || !complete" :loading="submitting">
      {{
        submitting
          ? (texts?.submitting ?? t('approve.approving'))
          : (texts?.submit ?? t('approve.approve'))
      }}
    </Button>
  </form>
</template>
