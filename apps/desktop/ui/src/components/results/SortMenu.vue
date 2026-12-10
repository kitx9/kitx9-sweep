<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, useId, watch } from 'vue';
import { t } from '../../i18n';
import { Icon } from '../icons';
import { SORT_KEYS, type SortKey } from './listGroups';

/** The toolbar's Sort button and its menu. */
const sort = defineModel<SortKey>({ required: true });

const open = ref(false);
const menuId = useId();
const root = ref<HTMLElement | null>(null);
const button = ref<HTMLButtonElement | null>(null);

const options = () => [...(root.value?.querySelectorAll<HTMLElement>('[role="menuitemradio"]') ?? [])];

function close(refocus = true): void {
  open.value = false;
  if (refocus) button.value?.focus();
}

function choose(key: SortKey): void {
  sort.value = key;
  close();
}

function onOutside(event: Event): void {
  if (!root.value?.contains(event.target as Node)) close(false);
}

watch(open, async (isOpen) => {
  if (!isOpen) {
    window.removeEventListener('pointerdown', onOutside, true);
    return;
  }
  window.addEventListener('pointerdown', onOutside, true);
  await nextTick();
  options()[SORT_KEYS.indexOf(sort.value)]?.focus();
});

onBeforeUnmount(() => window.removeEventListener('pointerdown', onOutside, true));

// The menu keeps its keys to itself, so the list behind does not move.
function onMenuKeydown(event: KeyboardEvent): void {
  event.stopPropagation();
  if (event.key === 'Escape' || event.key === 'Tab') {
    if (event.key === 'Escape') event.preventDefault();
    close(event.key === 'Escape');
    return;
  }
  const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
  if (step === 0) return;
  event.preventDefault();
  const all = options();
  const at = all.indexOf(document.activeElement as HTMLElement);
  all[(at + step + all.length) % all.length]?.focus();
}
</script>

<template>
  <div ref="root" class="relative flex">
    <button
      ref="button"
      type="button"
      class="grid size-7 place-items-center rounded-control text-muted hover:bg-sidebar-hover"
      :class="open ? 'bg-sidebar-hover' : ''"
      :aria-label="t('results.sort.label')"
      :title="t('results.sort.label')"
      aria-haspopup="menu"
      :aria-expanded="open"
      :aria-controls="open ? menuId : undefined"
      data-action="sort"
      @click="open = !open"
    >
      <Icon name="sort" :size="16" />
    </button>
    <Transition name="kx-pop">
      <div
        v-if="open"
        :id="menuId"
        role="menu"
        :aria-label="t('results.sort.label')"
        class="absolute top-full right-0 z-30 mt-1.5 min-w-[170px] origin-top rounded-lg border border-line-strong bg-surface/90 p-[5px] shadow-overlay backdrop-blur-xl"
        @keydown="onMenuKeydown"
      >
        <p class="px-2 pt-0.5 pb-1 text-caption font-semibold text-subtle" aria-hidden="true">
          {{ t('results.sort.label') }}
        </p>
        <button
          v-for="key in SORT_KEYS"
          :key="key"
          type="button"
          role="menuitemradio"
          tabindex="-1"
          :aria-checked="sort === key"
          :data-sort="key"
          class="flex h-[22px] w-full items-center gap-1.5 rounded-[4px] px-2 text-left text-body whitespace-nowrap text-text outline-none hover:bg-accent hover:text-accent-fg focus:bg-accent focus:text-accent-fg"
          @click="choose(key)"
        >
          <span class="flex w-3 shrink-0"><Icon v-if="sort === key" name="check" :size="12" /></span>
          {{ t(`results.sort.${key}`) }}
        </button>
      </div>
    </Transition>
  </div>
</template>
