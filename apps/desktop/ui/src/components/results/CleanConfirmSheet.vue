<script setup lang="ts">
import { computed } from 'vue';
import type { ConsumerItem } from '../../api/consumer';
import { isCheckFirst } from '../../composables/useCleanFlow';
import { t, tp } from '../../i18n';
import { formatEstimate, formatPath, formatSize } from '../../format';
import { Icon } from '../icons';
import RevealButton from '../reveal/RevealButton.vue';
import Button from '../ui/Button.vue';
import Sheet from '../ui/Sheet.vue';
import { itemTitle } from './format';

// The one light confirm of the clean. It only opens when the selection holds
// "Check first" items; it lists just those and says what else goes with them.
// The page runs the clean.
const props = defineProps<{ items: ConsumerItem[] }>();
const emit = defineEmits<{ cancel: []; confirm: [] }>();

const checkFirst = computed(() => props.items.filter(isCheckFirst));
const others = computed(() => props.items.length - checkFirst.value.length);
const total = computed(() => props.items.reduce((sum, item) => sum + item.bytes_reclaimable, 0));
</script>

<template>
  <Sheet :title="tp('results.confirm.title', checkFirst.length)" @close="emit('cancel')">
    <p class="text-muted">{{ tp('results.confirm.body', checkFirst.length) }}</p>
    <!-- Four rows show; the rest scroll. -->
    <ul
      class="mt-3 max-h-[212px] list-none divide-y divide-line overflow-y-auto rounded-card border border-line bg-surface"
      data-testid="check-first"
    >
      <li v-for="item in checkFirst" :key="item.id" class="flex h-[52px] items-center gap-2.5 px-3">
        <Icon name="eye" :size="16" class="shrink-0 text-risk-user-data" />
        <span class="mr-auto flex min-w-0 flex-col">
          <span class="truncate" data-testid="name">{{ itemTitle(item) }}</span>
          <span class="truncate text-caption text-subtle" :title="formatPath(item.path)" data-testid="path">{{
            formatPath(item.path)
          }}</span>
        </span>
        <RevealButton :path="item.path" :title="itemTitle(item)" class="shrink-0 !self-center" />
        <span class="shrink-0 tabular-nums" data-testid="size">{{ formatEstimate(item.bytes_reclaimable) }}</span>
      </li>
    </ul>
    <p v-if="others > 0" class="mt-2.5 text-muted" data-testid="with-others">
      {{ tp('results.confirm.withOthers', others, { size: formatSize(total) }) }}
    </p>
    <template #actions>
      <Button variant="secondary" data-action="cancel" @click="emit('cancel')">
        {{ t('results.confirm.cancel') }}
      </Button>
      <!-- The default button: Return confirms, Escape cancels. -->
      <Button variant="primary" data-action="confirm" data-autofocus @click="emit('confirm')">
        {{ t('results.confirm.clean') }}
      </Button>
    </template>
  </Sheet>
</template>
