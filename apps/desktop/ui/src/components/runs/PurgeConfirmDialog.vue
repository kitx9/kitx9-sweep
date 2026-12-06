<script setup lang="ts">
import { computed, ref } from 'vue';
import { t } from '../../i18n';
import Button from '../ui/Button.vue';

const props = defineProps<{ submitting: boolean }>();
const emit = defineEmits<{ cancel: []; confirm: [] }>();

const confirmText = ref('');
const canConfirm = computed(() => !props.submitting && confirmText.value === 'purge');

function handleConfirm() {
  if (canConfirm.value) {
    emit('confirm');
  }
}
</script>

<template>
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-text/40 p-4" role="dialog" aria-modal="true" :aria-label="t('runs.purge.dialogTitle')">
    <div class="w-full max-w-md rounded-card border border-line bg-surface p-5 shadow-lg">
      <h2 class="text-base font-semibold text-text">{{ t('runs.purge.dialogTitle') }}</h2>
      <div class="mt-3 space-y-2 text-sm text-text">
        <p>{{ t('runs.purge.retentionRule') }}</p>
        <p class="text-xs text-muted">{{ t('runs.purge.trashScopeNote') }}</p>
      </div>
      <p class="mt-3 rounded-control bg-danger-soft px-3 py-2 text-xs text-danger">
        {{ t('runs.purge.irreversibleWarning') }}
      </p>
      <div class="mt-4">
        <label for="purge-confirm-input" class="block text-xs font-medium text-muted">
          {{ t('runs.purge.confirmPrompt') }}
        </label>
        <input
          id="purge-confirm-input"
          v-model="confirmText"
          type="text"
          autocomplete="off"
          :disabled="submitting"
          :placeholder="t('runs.purge.confirmPlaceholder')"
          class="mt-1.5 w-full rounded-control border border-line bg-bg px-3 py-1.5 font-mono text-sm text-text placeholder:text-muted focus:border-danger focus:outline-none"
          @keydown.enter="handleConfirm"
        />
      </div>
      <div class="mt-5 flex justify-end gap-2">
        <Button variant="secondary" :disabled="submitting" @click="emit('cancel')">{{ t('runs.purge.cancel') }}</Button>
        <Button variant="danger" :disabled="!canConfirm" :loading="submitting" @click="handleConfirm">
          {{ submitting ? t('runs.purge.confirming') : t('runs.purge.confirm') }}
        </Button>
      </div>
    </div>
  </div>
</template>
