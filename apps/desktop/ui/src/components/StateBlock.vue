<script setup lang="ts">
defineProps<{
  kind: 'loading' | 'error' | 'empty';
  /** Error heading (error only). */
  title?: string;
  /** Loading/empty text, or the error detail. */
  message: string;
  /** Retry button label; the button shows only when set (error only). */
  retryLabel?: string;
}>();

const emit = defineEmits<{ retry: [] }>();
</script>

<template>
  <div
    v-if="kind === 'error'"
    role="alert"
    class="flex flex-col items-start gap-3 rounded-lg border border-rose-200 bg-rose-50 p-5 dark:border-rose-900 dark:bg-rose-950/50"
  >
    <div v-if="title" class="text-sm font-semibold text-rose-900 dark:text-rose-100">
      {{ title }}
    </div>
    <p class="text-sm text-rose-800 dark:text-rose-200">{{ message }}</p>
    <button
      v-if="retryLabel"
      type="button"
      class="rounded-md bg-rose-700 px-3 py-1.5 text-xs font-medium text-white hover:bg-rose-800 dark:bg-rose-600 dark:hover:bg-rose-500"
      @click="emit('retry')"
    >
      {{ retryLabel }}
    </button>
  </div>
  <div
    v-else
    :data-state="kind"
    class="flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-slate-300 py-16 text-sm text-slate-500 dark:border-slate-700 dark:text-slate-400"
  >
    {{ message }}
  </div>
</template>
