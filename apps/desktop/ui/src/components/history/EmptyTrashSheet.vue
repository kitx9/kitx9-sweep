<script setup lang="ts">
// The confirm of "Empty Trash…": the one place History shows the destructive
// colour. The view runs the purge.
import { t } from '../../i18n';
import Button from '../ui/Button.vue';
import Sheet from '../ui/Sheet.vue';

defineProps<{ busy: boolean }>();
const emit = defineEmits<{ cancel: []; confirm: [] }>();
</script>

<template>
  <Sheet :title="t('history.purge.confirmTitle')" :dismissible="!busy" @close="emit('cancel')">
    <div class="space-y-2 text-muted" data-part="purge-confirm">
      <p>{{ t('history.purge.confirmBody') }}</p>
      <p>{{ t('history.purge.confirmNote') }}</p>
    </div>
    <template #actions>
      <Button variant="secondary" :disabled="busy" data-action="purge-cancel" @click="emit('cancel')">
        {{ t('history.purge.cancel') }}
      </Button>
      <Button variant="danger" :loading="busy" data-action="purge-confirm" @click="emit('confirm')">
        {{ busy ? t('history.purge.confirming') : t('history.purge.confirm') }}
      </Button>
    </template>
  </Sheet>
</template>
