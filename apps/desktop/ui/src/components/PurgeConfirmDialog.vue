<script setup lang="ts">
import { computed, ref } from 'vue';
import { t } from '../i18n';

const props = defineProps<{
  submitting: boolean;
}>();

const emit = defineEmits<{
  cancel: [];
  confirm: [];
}>();

const confirmText = ref('');

const canConfirm = computed(() => !props.submitting && confirmText.value === 'purge');

function handleConfirm() {
  if (!canConfirm.value) {
    return;
  }
  emit('confirm');
}
</script>

<template>
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-4"
    role="dialog"
    aria-modal="true"
    :aria-label="t('runs.purge.dialogTitle')"
  >
    <div
      class="w-full max-w-md rounded-lg border border-line bg-surface p-5 shadow-xl"
    >
      <h2 class="text-base font-semibold text-text">
        {{ t('runs.purge.dialogTitle') }}
      </h2>

      <div class="mt-3 space-y-2 text-sm text-muted">
        <p>{{ t('runs.purge.retentionRule') }}</p>
        <p class="text-xs text-muted">
          {{ t('runs.purge.trashScopeNote') }}
        </p>
      </div>

      <p
        class="mt-3 rounded-md border border-danger-line bg-danger-soft px-3 py-2 text-xs text-danger"
      >
        {{ t('runs.purge.irreversibleWarning') }}
      </p>

      <div class="mt-4">
        <label
          for="purge-confirm-input"
          class="block text-xs font-medium text-muted"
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
          class="mt-1.5 w-full rounded-md border border-line-strong bg-surface px-3 py-1.5 font-mono text-sm text-text placeholder:text-subtle focus:border-danger focus:outline-none"
          @keydown.enter="handleConfirm"
        />
      </div>

      <div class="mt-5 flex justify-end gap-2">
        <button
          type="button"
          class="rounded-md border border-line-strong bg-surface px-3 py-1.5 text-sm font-medium text-muted hover:bg-surface-2 disabled:opacity-50"
          :disabled="submitting"
          @click="emit('cancel')"
        >
          {{ t('runs.purge.cancel') }}
        </button>
        <button
          type="button"
          class="rounded-md bg-danger-solid px-3.5 py-1.5 text-sm font-medium text-danger-fg hover:bg-danger-hover disabled:cursor-not-allowed disabled:opacity-40"
          :disabled="!canConfirm"
          @click="handleConfirm"
        >
          {{ submitting ? t('runs.purge.confirming') : t('runs.purge.confirm') }}
        </button>
      </div>
    </div>
  </div>
</template>
