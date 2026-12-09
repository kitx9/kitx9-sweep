<script setup lang="ts">
import { computed } from 'vue';
import type { ConsumerItem } from '../../api/consumer';
import { isCheckFirst } from '../../composables/useCleanFlow';
import { t } from '../../i18n';
import { formatEstimate } from '../../format';
import Button from '../ui/Button.vue';
import Sheet from '../ui/Sheet.vue';
import { itemTitle } from './format';

// The one light confirm of the clean. It only opens when the selection holds
// "Check first" items, and it lists just those. The page runs the clean.
const props = defineProps<{ items: ConsumerItem[] }>();
const emit = defineEmits<{ cancel: []; confirm: [] }>();

const checkFirst = computed(() => props.items.filter(isCheckFirst));
</script>

<template>
  <Sheet :title="t('results.confirm.title')" @close="emit('cancel')">
    <p>{{ t('results.confirm.body') }}</p>
    <ul class="mt-3 list-none rounded-control bg-surface-2 px-3 py-2" data-testid="check-first">
      <li v-for="item in checkFirst" :key="item.id" class="flex justify-between gap-3">
        <span class="min-w-0 truncate">{{ itemTitle(item) }}</span>
        <span class="shrink-0 text-muted">{{ formatEstimate(item.bytes_reclaimable) }}</span>
      </li>
    </ul>
    <template #actions>
      <Button variant="secondary" data-action="cancel" @click="emit('cancel')">
        {{ t('results.confirm.cancel') }}
      </Button>
      <Button variant="primary" data-action="confirm" @click="emit('confirm')">
        {{ t('results.confirm.clean') }}
      </Button>
    </template>
  </Sheet>
</template>
