<script setup lang="ts">
import { Minus, Plus } from 'lucide-vue-next';
import { ref } from 'vue';
import { pickFolder } from '../../api/dialog';
import { formatApiError } from '../../api/errors';
import { formatPath } from '../../format';
import { t } from '../../i18n';
import Button from '../ui/Button.vue';

const props = defineProps<{
  paths: string[];
  /** Accessible name of a row's remove button. */
  removeLabel: (path: string) => string;
  addLabel: string;
  /** Shown inside the box when there are no rows. */
  emptyText?: string;
  /** A row that cannot be removed, and why. */
  locked?: { path: string; reason: string } | null;
  addDisabled?: boolean;
}>();

const emit = defineEmits<{ add: [path: string]; remove: [path: string] }>();

const picking = ref(false);
const pickError = ref<string | null>(null);

async function add(): Promise<void> {
  picking.value = true;
  pickError.value = null;
  try {
    const path = await pickFolder();
    if (path !== null) emit('add', path);
  } catch (err) {
    pickError.value = formatApiError(err, t('settings.pickFailed'));
  } finally {
    picking.value = false;
  }
}

function lockReason(path: string): string | undefined {
  return props.locked?.path === path ? props.locked.reason : undefined;
}
</script>

<template>
  <ul class="divide-y divide-line">
    <li
      v-for="path in paths"
      :key="path"
      class="flex min-h-10 items-center gap-2.5 px-card py-2"
      data-testid="folder-row"
    >
      <slot name="icon" />
      <span class="min-w-0 flex-1 truncate text-body text-text" :title="path">{{ formatPath(path) }}</span>
      <slot name="meta" :path="path" />
      <button
        type="button"
        class="inline-flex size-[22px] shrink-0 items-center justify-center rounded-full border border-control-line bg-control text-muted shadow-control transition-colors duration-150 ease-native enabled:hover:bg-control-hover enabled:hover:text-text disabled:opacity-40"
        :aria-label="removeLabel(path)"
        :title="lockReason(path)"
        :disabled="lockReason(path) !== undefined"
        data-testid="remove-folder"
        @click="emit('remove', path)"
      >
        <Minus class="size-3" :stroke-width="2" aria-hidden="true" />
      </button>
    </li>
    <li v-if="paths.length === 0 && emptyText" class="px-card py-2.5 text-caption text-muted" data-testid="folder-empty">
      {{ emptyText }}
    </li>
    <li class="flex min-h-10 flex-wrap items-center justify-between gap-x-3 gap-y-1 px-card py-2">
      <Button size="sm" :disabled="addDisabled || picking" data-testid="add-folder" @click="add">
        <Plus class="size-3" :stroke-width="2" aria-hidden="true" />
        {{ addLabel }}
      </Button>
      <slot name="footer" />
      <p v-if="pickError" role="alert" class="w-full text-caption text-danger">{{ pickError }}</p>
    </li>
  </ul>
</template>
