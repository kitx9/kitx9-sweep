<script setup lang="ts">
import { computed } from 'vue';
import type { ItemView } from '../../api/types.gen';
import { formatPath } from '../../format';
import { formatBytes, t } from '../../i18n';
import { Lock } from 'lucide-vue-next';
import RiskBadge from '../RiskBadge.vue';
import Button from '../ui/Button.vue';
import { isLocked } from './groups';

const props = defineProps<{ item: ItemView; selected: boolean; active: boolean }>();
const emit = defineEmits<{ toggle: []; explain: [] }>();

const locked = computed(() => isLocked(props.item));

function itemName(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

function onSpace(event: KeyboardEvent) {
  // The checkbox handles Space natively; only act when the row itself has focus.
  if (event.target !== event.currentTarget) {
    return;
  }
  event.preventDefault();
  if (!locked.value) {
    emit('toggle');
  }
}
</script>

<template>
  <li
    tabindex="0"
    :data-locked="locked ? 'true' : undefined"
    :aria-disabled="locked ? 'true' : undefined"
    class="grid grid-cols-[auto_minmax(0,1fr)_auto] items-start gap-x-3 border-t border-line px-4 py-3 outline-none focus-visible:bg-surface-2 focus-visible:ring-2 focus-visible:ring-accent hover:bg-surface-2"
    :class="[locked ? 'opacity-60' : '', active ? 'bg-accent-soft' : '']"
    @keydown.space="onSpace"
  >
    <input
      type="checkbox"
      :checked="selected"
      :disabled="locked"
      :aria-label="t('scan.selectItem', { path: item.path })"
      class="mt-1 size-4 accent-accent disabled:cursor-not-allowed"
      @change="emit('toggle')"
    />
    <div class="min-w-0">
      <div class="flex flex-wrap items-center gap-2">
        <Lock
          v-if="locked"
          data-testid="scan-lock"
          class="size-3.5 shrink-0 text-muted"
          :stroke-width="1.75"
          role="img"
          :aria-label="t('scan.locked')"
        />
        <span class="truncate text-body font-medium text-text">{{ itemName(item.path) }}</span>
        <RiskBadge :risk="item.risk" />
      </div>
      <div class="mt-0.5 truncate font-mono text-caption text-muted" :title="item.path">
        {{ formatPath(item.path) }}
      </div>
      <div class="mt-1 text-caption text-muted">
        {{ item.reason }}<template v-if="item.cost"> · {{ item.cost }}</template>
      </div>
      <div v-if="item.contains_protected" class="mt-1 text-caption text-muted">
        {{ t('scan.containsProtected') }}
      </div>
      <div v-if="item.held_by.length > 0" class="mt-1 text-caption text-muted">
        {{
          t('scan.heldBy', {
            processes: item.held_by.map((p) => `${p.name} (${p.pid})`).join(', '),
          })
        }}
      </div>
      <div
        v-else-if="item.exclusion && !item.contains_protected"
        class="mt-1 text-caption text-muted"
        data-testid="scan-exclusion"
      >
        {{ item.exclusion.message }}
      </div>
    </div>
    <div class="flex flex-col items-end gap-2">
      <span class="text-body font-medium tabular-nums text-text">
        {{ item.estimate ? '~' : '' }}{{ formatBytes(item.bytes_reclaimable) }}
      </span>
      <Button size="sm" variant="ghost" @click="emit('explain')">{{ t('scan.explainButton') }}</Button>
    </div>
  </li>
</template>
