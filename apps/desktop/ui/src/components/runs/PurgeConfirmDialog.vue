<script setup lang="ts">
import { computed, ref } from 'vue';
import { t } from '../../i18n';
import Button from '../ui/Button.vue';
import Sheet from '../ui/Sheet.vue';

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
  <Sheet :title="t('runs.purge.dialogTitle')" :dismissible="!submitting" @close="emit('cancel')">
    <div class="space-y-2">
      <p>{{ t('runs.purge.retentionRule') }}</p>
      <p class="text-caption text-muted">{{ t('runs.purge.trashScopeNote') }}</p>
    </div>
    <p class="mt-3 rounded-control bg-danger-soft px-3 py-2 text-caption text-danger">
      {{ t('runs.purge.irreversibleWarning') }}
    </p>
    <div class="mt-4">
      <label for="purge-confirm-input" class="block text-caption font-medium text-muted">
        {{ t('runs.purge.confirmPrompt') }}
      </label>
      <input
        id="purge-confirm-input"
        v-model="confirmText"
        type="text"
        autocomplete="off"
        :disabled="submitting"
        :placeholder="t('runs.purge.confirmPlaceholder')"
        class="kx-field mt-1.5 w-full font-mono"
        @keydown.enter="handleConfirm"
      />
    </div>
    <template #actions>
      <Button variant="secondary" :disabled="submitting" @click="emit('cancel')">{{ t('runs.purge.cancel') }}</Button>
      <Button variant="danger" :disabled="!canConfirm" :loading="submitting" @click="handleConfirm">
        {{ submitting ? t('runs.purge.confirming') : t('runs.purge.confirm') }}
      </Button>
    </template>
  </Sheet>
</template>
