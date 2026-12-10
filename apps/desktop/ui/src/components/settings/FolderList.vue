<script setup lang="ts">
import { computed, ref } from 'vue';
import { pickFolder } from '../../api/dialog';
import { formatApiError } from '../../api/errors';
import { formatPath } from '../../format';
import { t } from '../../i18n';
import ListEditBar from './ListEditBar.vue';

const props = defineProps<{
  paths: string[];
  /** Accessible name of the list. */
  label: string;
  /** Accessible name of the − button for the selected row. */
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

// The chosen row. A path that is not (or no longer) listed counts as nothing
// chosen, so a row just added is selected as soon as it is saved.
const chosen = ref<string | null>(null);
const selected = computed(() =>
  chosen.value !== null && props.paths.includes(chosen.value) ? chosen.value : null,
);
/** The one row reached with Tab; the arrows move between the rest. */
const tabbable = computed(() => selected.value ?? props.paths[0]);
const lockReason = computed(() =>
  props.locked && props.locked.path === selected.value ? props.locked.reason : undefined,
);

const list = ref<HTMLElement | null>(null);

function rowOf(path: string): HTMLElement | undefined {
  const rows = list.value?.querySelectorAll<HTMLElement>('[data-path]') ?? [];
  return [...rows].find((row) => row.dataset.path === path);
}

function select(path: string): void {
  chosen.value = path;
  // WebKit does not focus a clicked element that is not a control, and the
  // keys below need the focus.
  rowOf(path)?.focus();
}

async function add(): Promise<void> {
  picking.value = true;
  pickError.value = null;
  try {
    const path = await pickFolder();
    if (path !== null) {
      chosen.value = path;
      emit('add', path);
    }
  } catch (err) {
    pickError.value = formatApiError(err, t('settings.pickFailed'));
  } finally {
    picking.value = false;
  }
}

/** Removes the selected row and moves the selection to its neighbour. */
function removeSelected(): void {
  const path = selected.value;
  if (path === null || lockReason.value !== undefined) return;
  const at = props.paths.indexOf(path);
  const next = props.paths[at + 1] ?? props.paths[at - 1];
  // Focus follows only if it was on the list (the keyboard), not on the button.
  const hadFocus = list.value?.contains(document.activeElement) ?? false;
  chosen.value = next ?? null;
  if (next !== undefined && hadFocus) rowOf(next)?.focus();
  emit('remove', path);
}

function onKeydown(event: KeyboardEvent, index: number): void {
  const last = props.paths.length - 1;
  const targets: Record<string, number> = {
    ArrowUp: Math.max(index - 1, 0),
    ArrowDown: Math.min(index + 1, last),
    Home: 0,
    End: last,
    ' ': index,
    Enter: index,
  };
  const target = targets[event.key];
  if (target !== undefined) {
    event.preventDefault();
    select(props.paths[target]!);
  } else if (event.key === 'Delete' || event.key === 'Backspace') {
    event.preventDefault();
    removeSelected();
  } else if (event.key === 'Escape') {
    chosen.value = null;
  }
}
</script>

<template>
  <div ref="list">
    <TransitionGroup tag="ul" name="kx-folder" role="listbox" :aria-label="label" class="kx-folders">
      <li
        v-for="(path, index) in paths"
        :key="path"
        role="option"
        :aria-selected="path === selected ? 'true' : 'false'"
        :tabindex="path === tabbable ? 0 : -1"
        class="kx-folder flex h-[38px] items-center gap-2.5 px-3 text-body text-text select-none"
        :data-path="path"
        data-testid="folder-row"
        @click="select(path)"
        @keydown="onKeydown($event, index)"
      >
        <slot name="icon" />
        <span class="min-w-0 flex-1 truncate" :title="path">{{ formatPath(path) }}</span>
        <slot name="meta" :path="path" />
      </li>
    </TransitionGroup>
    <p
      v-if="paths.length === 0 && emptyText"
      class="flex min-h-[38px] items-center px-3 py-2 text-caption text-muted"
      data-testid="folder-empty"
    >
      {{ emptyText }}
    </p>
    <p v-if="pickError" role="alert" class="px-3 pb-2 text-caption text-danger">{{ pickError }}</p>
    <ListEditBar
      :add-label="addLabel"
      :remove-label="selected === null ? t('settings.list.remove') : removeLabel(selected)"
      :add-disabled="addDisabled || picking"
      :remove-disabled="selected === null || lockReason !== undefined"
      :remove-hint="lockReason"
      @add="add"
      @remove="removeSelected"
    >
      <slot name="actions" />
    </ListEditBar>
  </div>
</template>

<style scoped>
.kx-folder {
  position: relative;
  overflow: hidden;
  transition: background-color var(--kx-duration-fade) var(--kx-ease);
}
.kx-folder:hover {
  background-color: var(--kx-surface-2);
}
.kx-folder:focus-visible {
  outline-offset: -3px;
}
/* Inset hairlines between rows. */
.kx-folder + .kx-folder::before {
  content: '';
  position: absolute;
  top: 0;
  right: 0;
  left: 12px;
  height: 0.5px;
  background: var(--kx-line);
}

/* The selection: a rounded accent bar, with everything on it in white. */
.kx-folder[aria-selected='true'] {
  margin-inline: 4px;
  padding-inline: 8px;
  border-radius: var(--radius-control);
  background-color: var(--kx-accent);
  color: var(--kx-accent-fg);
}
/* The bar already shows where the keyboard is. */
.kx-folder[aria-selected='true']:focus-visible {
  outline: none;
}
.kx-folder[aria-selected='true'] :deep(*) {
  color: inherit;
}
.kx-folder[aria-selected='true'] :deep([data-tone]) {
  background-color: rgb(255 255 255 / 0.2);
}
.kx-folder[aria-selected='true']::before,
.kx-folder[aria-selected='true'] + .kx-folder::before {
  opacity: 0;
}

/* Rows slide in and out. */
.kx-folder-enter-active,
.kx-folder-leave-active {
  transition:
    height var(--kx-duration-spring) var(--kx-spring),
    opacity var(--kx-duration-spring) var(--kx-spring),
    transform var(--kx-duration-spring) var(--kx-spring);
}
.kx-folder-enter-from,
.kx-folder-leave-to {
  height: 0;
  opacity: 0;
}
.kx-folder-leave-to {
  transform: translateX(-12px);
}
</style>
