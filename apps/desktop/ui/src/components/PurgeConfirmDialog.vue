<script setup lang="ts">
import { computed, ref } from 'vue';
import { t } from '../i18n';

const props = defineProps<{
  submitting: boolean;
}>();

const emit = defineEmits<{
  cancel: [];
  confirm: [payload: { now: boolean }];
}>();

const confirmText = ref('');
const purgeNow = ref(false);

const canConfirm = computed(() => !props.submitting && confirmText.value === 'purge');

function handleConfirm() {
  if (!canConfirm.value) {
    return;
  }
  emit('confirm', { now: purgeNow.value });
}
</script>

<template>
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/50 p-4"
    role="dialog"
    aria-modal="true"
    :aria-label="t('runs.purge.dialogTitle')"
  >
    <div
      class="w-full max-w-md rounded-lg border border-slate-200 bg-white p-5 shadow-xl dark:border-slate-800 dark:bg-slate-900"
    >
      <h2 class="text-base font-semibold text-slate-900 dark:text-slate-100">
        {{ t('runs.purge.dialogTitle') }}
      </h2>

      <div class="mt-3 space-y-2 text-sm text-slate-700 dark:text-slate-300">
        <p>{{ t('runs.purge.retentionRule') }}</p>
        <p class="text-xs text-slate-600 dark:text-slate-400">
          {{ t('runs.purge.trashScopeNote') }}
        </p>
      </div>

      <p
        class="mt-3 rounded-md border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-800 dark:border-rose-900 dark:bg-rose-950/50 dark:text-rose-200"
      >
        {{ t('runs.purge.irreversibleWarning') }}
      </p>

      <label class="mt-4 flex cursor-pointer items-start gap-2.5 text-xs text-slate-700 dark:text-slate-300">
        <input
          v-model="purgeNow"
          type="checkbox"
          :disabled="submitting"
          class="mt-0.5 h-4 w-4 rounded border-slate-300 text-rose-600"
        />
        <span>
          <span class="block font-medium text-slate-900 dark:text-slate-100">
            {{ t('runs.purge.purgeNowLabel') }}
          </span>
          <span class="block text-slate-500 dark:text-slate-400">
            {{ t('runs.purge.purgeNowHint') }}
          </span>
        </span>
      </label>

      <div class="mt-4">
        <label
          for="purge-confirm-input"
          class="block text-xs font-medium text-slate-700 dark:text-slate-300"
        >
          {{ t('runs.purge.confirmPrompt') }}
        </label>
        <input
          id="purge-confirm-input"
          v-model="confirmText"
          type="text"
          autocomplete="off"
          :disabled="submitting"
          :placeholder="t('runs.purge.confirmPlaceholder')"
          class="mt-1.5 w-full rounded-md border border-slate-300 bg-white px-3 py-1.5 font-mono text-sm text-slate-900 placeholder:text-slate-400 focus:border-rose-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
          @keydown.enter="handleConfirm"
        />
      </div>

      <div class="mt-5 flex justify-end gap-2">
        <button
          type="button"
          class="rounded-md border border-slate-300 bg-white px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:bg-slate-800"
          :disabled="submitting"
          @click="emit('cancel')"
        >
          {{ t('runs.purge.cancel') }}
        </button>
        <button
          type="button"
          class="rounded-md bg-rose-600 px-3.5 py-1.5 text-sm font-medium text-white hover:bg-rose-700 disabled:cursor-not-allowed disabled:opacity-40 dark:bg-rose-500 dark:hover:bg-rose-400"
          :disabled="!canConfirm"
          @click="handleConfirm"
        >
          {{ submitting ? t('runs.purge.confirming') : t('runs.purge.confirm') }}
        </button>
      </div>
    </div>
  </div>
</template>
