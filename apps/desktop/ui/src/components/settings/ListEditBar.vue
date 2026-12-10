<script setup lang="ts">
import { Icon } from '../icons';

defineProps<{
  addLabel: string;
  removeLabel: string;
  addDisabled?: boolean;
  removeDisabled?: boolean;
  /** Why the selected row cannot be removed. */
  removeHint?: string;
}>();

defineEmits<{ add: []; remove: [] }>();

const BUTTON =
  'grid h-5 w-6 shrink-0 place-items-center rounded-[4px] text-muted transition-colors duration-fade enabled:hover:bg-surface-3 enabled:hover:text-text enabled:active:bg-line-strong disabled:opacity-35';
</script>

<template>
  <!-- The +/− bar under a list: + adds a row, − removes the selected one.
       Anything in the slot sits at the far end. -->
  <div class="flex min-h-[31px] items-center border-t border-line px-2 py-[5px]" data-part="list-edit-bar">
    <button
      type="button"
      :class="BUTTON"
      :aria-label="addLabel"
      :title="addLabel"
      :disabled="addDisabled"
      data-testid="add-folder"
      @click="$emit('add')"
    >
      <Icon name="plus" :size="14" />
    </button>
    <span class="mx-0.5 h-3.5 w-px bg-line-strong" aria-hidden="true" />
    <button
      type="button"
      :class="BUTTON"
      :aria-label="removeLabel"
      :title="removeHint ?? removeLabel"
      :disabled="removeDisabled"
      data-testid="remove-folder"
      @click="$emit('remove')"
    >
      <Icon name="minus" :size="14" />
    </button>
    <div class="ml-auto flex min-w-0 items-center pr-1">
      <slot />
    </div>
  </div>
</template>
