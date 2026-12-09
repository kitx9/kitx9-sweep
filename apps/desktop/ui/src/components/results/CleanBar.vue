<script setup lang="ts">
import { computed } from 'vue';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { t, tp } from '../../i18n';
import { formatSize } from '../../format';
import Button from '../ui/Button.vue';

const { selectedItems, selectedBytes } = useCleanFlow();
const props = defineProps<{ busy?: boolean }>();
const emit = defineEmits<{ clean: [] }>();

const summary = computed(() =>
  selectedItems.value.length === 0
    ? t('results.bar.none')
    : tp('results.bar.selected', selectedItems.value.length, { size: formatSize(selectedBytes.value) }),
);
</script>

<template>
  <!-- Pinned under the list: what is ticked, and the way to clean it. -->
  <div
    class="flex shrink-0 flex-wrap items-center justify-end gap-x-5 gap-y-2 border-t border-line bg-bg px-page py-3"
    data-part="clean-bar"
  >
    <div class="flex flex-col items-end gap-0.5 text-right">
      <p class="text-section font-semibold text-text" data-part="summary">{{ summary }}</p>
      <p class="text-caption text-muted">{{ t('results.bar.note') }}</p>
    </div>
    <Button
      variant="primary"
      :disabled="selectedItems.length === 0 || props.busy"
      data-action="clean"
      @click="emit('clean')"
    >
      {{ t('results.bar.clean') }}
    </Button>
  </div>
</template>
