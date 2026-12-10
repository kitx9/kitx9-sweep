<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import type { ConsumerItem } from '../../api/consumer';
import { detectedProjectFolders, getSettings } from '../../api/settings';
import type { Category } from '../../api/types.gen';
import { isLocked, useCleanFlow } from '../../composables/useCleanFlow';
import { t } from '../../i18n';
import { listGroups, type SortKey } from './listGroups';
import { groupNodeId } from './mapNodes';
import { isProjectBuild } from './project';
import ResultGroup from './ResultGroup.vue';

const props = withDefaults(defineProps<{ query?: string; sort?: SortKey }>(), { query: '', sort: 'size' });

const emit = defineEmits<{ 'clear-query': [] }>();

/** The row the Details pane shows. */
const selectedId = defineModel<string | null>('selectedId', { default: null });

const { state, setIncluded } = useCleanFlow();

// The flow hands out its items read-only; the list only reads them.
const items = computed(() => state.items as ConsumerItem[]);
const groups = computed(() => listGroups(items.value, props.query, props.sort));

const folded = ref(new Set<Category>());
/** A search shows its matches, even in a folded group. */
const isCollapsed = (category: Category) => !props.query.trim() && folded.value.has(category);

function toggleCollapsed(category: Category): void {
  const next = new Set(folded.value);
  if (!next.delete(category)) next.add(category);
  folded.value = next;
}

const listed = computed(() => groups.value.flatMap((group) => group.items));
/** The rows on screen, top to bottom: what the arrow keys walk through. */
const visibleIds = computed(() =>
  groups.value.filter((g) => !isCollapsed(g.category)).flatMap((g) => g.items.map((item) => item.id)),
);
const tabbableId = computed(() =>
  selectedId.value !== null && visibleIds.value.includes(selectedId.value)
    ? selectedId.value
    : (visibleIds.value[0] ?? null),
);

function include(ids: string[], included: boolean): void {
  for (const id of ids) setIncluded(id, included);
}

const list = ref<HTMLElement | null>(null);

async function selectAndReveal(id: string): Promise<void> {
  selectedId.value = id;
  await nextTick();
  const row = [...(list.value?.querySelectorAll<HTMLElement>('[data-item-id]') ?? [])].find(
    (el) => el.dataset.itemId === id,
  );
  row?.focus({ preventScroll: true });
  row?.scrollIntoView?.({ block: 'nearest' });
}

/** Moves the selection one row; with none yet, starts at the near end. */
function move(step: 1 | -1): void {
  const ids = visibleIds.value;
  if (ids.length === 0) return;
  const at = selectedId.value === null ? -1 : ids.indexOf(selectedId.value);
  const next = at === -1 ? (step === 1 ? 0 : ids.length - 1) : Math.min(ids.length - 1, Math.max(0, at + step));
  void selectAndReveal(ids[next]!);
}

/** Text is being typed here, so the keys are not for the list. */
function isTyping(target: Element): boolean {
  return target.matches('input:not([type="checkbox"]):not([type="radio"]), textarea, select, [contenteditable="true"]');
}

function onKeydown(event: KeyboardEvent): void {
  if (event.defaultPrevented || event.altKey) return;
  // A sheet is open: the keys are its own.
  if (document.querySelector('[aria-modal="true"]')) return;
  const target = event.target instanceof Element ? event.target : document.body;
  if (isTyping(target)) return;
  const command = event.metaKey || event.ctrlKey;

  // Cmd+A ticks every listed item that can be cleaned; with Shift, unticks them.
  if (command && event.key.toLowerCase() === 'a') {
    event.preventDefault();
    include(
      listed.value.filter((item) => !isLocked(item)).map((item) => item.id),
      !event.shiftKey,
    );
    return;
  }
  if (command) return;

  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault();
    move(event.key === 'ArrowDown' ? 1 : -1);
  } else if (event.key === ' ') {
    // A focused button or box takes its own Space.
    if (target.closest('button, a, input')) return;
    event.preventDefault();
    const item = listed.value.find((i) => i.id === selectedId.value);
    if (item && visibleIds.value.includes(item.id)) {
      include([item.id], !state.included.has(item.id));
    }
  } else if (event.key === 'Escape') {
    if (props.query) {
      emit('clear-query');
    } else if (selectedId.value !== null) {
      selectedId.value = null;
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    }
  }
}

// The first row is selected when the list opens, so the Details pane has
// something to say; a selection that is still there is kept, and a group picked
// on the Map becomes its first row.
watch(
  items,
  () => {
    const current = selectedId.value;
    if (items.value.some((item) => item.id === current)) return;
    const group = groups.value.find((g) => groupNodeId(g.category) === current);
    selectedId.value = group?.items[0]?.id ?? visibleIds.value[0] ?? null;
  },
  { immediate: true },
);

/** The code folders the scan looks in, for the Projects caption. */
const codeFolders = ref<string[]>([]);

onMounted(async () => {
  window.addEventListener('keydown', onKeydown);
  // The row picked on the Map may be far down the list.
  const current = list.value?.querySelector<HTMLElement>('[aria-current="true"]');
  current?.scrollIntoView?.({ block: 'nearest' });
  if (!items.value.some(isProjectBuild)) return;
  try {
    // The saved project folders, or the detected ones while none are saved.
    const saved = (await getSettings()).project_roots ?? [];
    codeFolders.value = saved.length > 0 ? saved : await detectedProjectFolders();
  } catch {
    // The caption simply leaves the code folders out.
  }
});

onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown));

defineExpose({ move });
</script>

<template>
  <!-- One row per item, grouped by tool. The box of each row is the item's
       place in the clean; locked rows say why they cannot be ticked. -->
  <div ref="list" role="group" :aria-label="t('results.list.label')" class="bg-surface pb-2" data-part="results-list">
    <ResultGroup
      v-for="group in groups"
      :key="group.category"
      :group="group"
      :included="state.included"
      :selected-id="selectedId"
      :tabbable-id="tabbableId"
      :collapsed="isCollapsed(group.category)"
      :code-folders="codeFolders"
      @toggle-collapsed="toggleCollapsed(group.category)"
      @include="include"
      @select="selectedId = $event"
    />
    <p v-if="groups.length === 0" class="px-6 py-10 text-center text-body text-subtle" data-part="no-match">
      {{ t('results.search.none', { query: query.trim() }) }}
    </p>
  </div>
</template>
