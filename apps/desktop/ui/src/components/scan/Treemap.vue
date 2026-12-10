<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, type CSSProperties } from 'vue';
import { formatEstimate } from '../../format';
import { t } from '../../i18n';
import { Icon } from '../icons';
import type { Rect } from './squarify';
import { describeNode, type TreemapNode } from './treemap';
import { itemsOf, layoutMap } from './treemapLayout';

const props = defineProps<{
  /** The groups of the map; their children are the tiles. */
  nodes: TreemapNode[];
  /** The inspected tile or group. The page sets it from `inspect`. */
  selectedId?: string | null;
  /** Items on their way to the Trash: their tiles shrink away. */
  leaving?: ReadonlySet<string>;
  /** Items an Undo just put back: their tiles grow in. */
  returning?: ReadonlySet<string>;
}>();

const emit = defineEmits<{
  /** A tile or a group was clicked, or Enter was pressed on it. */
  inspect: [id: string];
  /**
   * The pointer moved over a tile or a group name; `null` once it leaves the
   * map. Moved, so a tile that a zoom slides under a still pointer does not count.
   */
  hover: [id: string | null];
}>();

/**
 * The group the map is zoomed into; `null` shows them all. The map sets it
 * itself on a double-click. A page can zoom from outside (the Details pane's
 * "Look inside") through `v-model:open-id`.
 */
const openId = defineModel<string | null>('openId', { default: null });

/** The open group. An id the map does not know zooms into nothing. */
const open = computed(() => props.nodes.find((node) => node.id === openId.value) ?? null);
const totalBytes = computed(() => props.nodes.reduce((sum, node) => sum + node.sizeBytes, 0));

/* The map is laid out in pixels, so it measures its box. Until it can (and in
   tests, which have no layout) it takes this size. */
const canvas = ref<HTMLElement | null>(null);
const size = ref({ width: 720, height: 460 });
/** Resizing the window must not set the tiles gliding: only a zoom does. */
const still = ref(true);
let observer: ResizeObserver | undefined;
let frame = 0;

function settle(): void {
  cancelAnimationFrame(frame);
  // Two frames: the new places are drawn once before motion comes back.
  frame = requestAnimationFrame(() => {
    frame = requestAnimationFrame(() => {
      still.value = false;
    });
  });
}

function measure(): void {
  const width = canvas.value?.clientWidth ?? 0;
  const height = canvas.value?.clientHeight ?? 0;
  if (width > 0 && height > 0 && (width !== size.value.width || height !== size.value.height)) {
    still.value = true;
    size.value = { width, height };
    settle();
  }
}

onMounted(() => {
  measure();
  settle();
  if (typeof ResizeObserver !== 'undefined' && canvas.value) {
    observer = new ResizeObserver(measure);
    observer.observe(canvas.value);
  }
});
onBeforeUnmount(() => {
  observer?.disconnect();
  cancelAnimationFrame(frame);
});

function box(rect: Rect): CSSProperties {
  return {
    left: `${rect.x}px`,
    top: `${rect.y}px`,
    width: `${rect.width}px`,
    height: `${rect.height}px`,
  };
}

/** A tile shows its name from 70 × 34 px, and its size under it from 46 px high. */
const NAME_FITS = { width: 70, height: 34 };
const SIZE_FITS_HEIGHT = 46;

const frames = computed(() =>
  layoutMap(props.nodes, open.value?.id ?? null, size.value).map((group) => {
    const color = `var(--kx-map-${group.node.colorToken ?? 'gray'})`;
    const total = formatEstimate(Math.max(0, group.node.sizeBytes));
    return {
      node: group.node,
      // The frame goes with its last tile.
      leaving:
        group.tiles.length > 0 && group.tiles.every(({ node }) => props.leaving?.has(node.id) ?? false),
      hidden: group.hidden,
      named: group.named,
      selected: props.selectedId === group.node.id,
      size: total,
      style: { ...box(group.rect), '--kx-tile': color },
      tiles: group.tiles.map(({ node, rect }) => {
        const state = describeNode(node);
        const bytes = formatEstimate(Math.max(0, node.sizeBytes));
        const out = state.excluded === 'excluded';
        const named = rect.width >= NAME_FITS.width && rect.height >= NAME_FITS.height;
        return {
          node,
          fill: out ? 'excluded' : 'included',
          selected: props.selectedId === node.id,
          leaving: props.leaving?.has(node.id) ?? false,
          returning: props.returning?.has(node.id) ?? false,
          named,
          sized: named && rect.height >= SIZE_FITS_HEIGHT,
          size: bytes,
          style: { ...box(rect), '--kx-tile': color },
          label: [node.label, bytes, out ? t('results.map.leftOut') : null]
            .filter(Boolean)
            .join(', '),
        };
      }),
    };
  }),
);

function zoom(group: TreemapNode): void {
  if (!open.value) {
    openId.value = group.id;
  }
}

/** Enter inspects, and zooms into the group; a double-click only zooms. */
function pressEnter(id: string, group: TreemapNode): void {
  emit('inspect', id);
  zoom(group);
}

function back(event: KeyboardEvent): void {
  if (open.value) {
    event.preventDefault();
    event.stopPropagation();
    openId.value = null;
  }
}

watch(
  () => open.value?.id,
  async () => {
    // What the pointer was over has moved away.
    emit('hover', null);
    // A click that came with the zoom has set the selection by now.
    await nextTick();
    const group = open.value;
    if (!group) return;
    const items = itemsOf(group);
    if (!items.some((item) => item.id === props.selectedId)) {
      const largest = items.reduce((a, b) => (b.sizeBytes > a.sizeBytes ? b : a));
      emit('inspect', largest.id);
    }
  },
);
</script>

<template>
  <div
    class="flex min-h-0 min-w-0 flex-col gap-2 bg-surface px-3.5 py-2.5"
    @keydown.esc="back"
  >
    <nav :aria-label="t('results.map.levelLabel')" class="flex h-6 items-center gap-1 text-caption">
      <button
        type="button"
        class="shrink-0 rounded-control px-1.5 py-0.5"
        :class="open ? 'font-medium text-accent-strong hover:bg-surface-3' : 'font-semibold text-text'"
        :aria-current="open ? undefined : 'true'"
        data-part="crumb-root"
        @click="openId = null"
      >
        {{ t('results.map.allFound') }}<template v-if="!open"> · {{ formatEstimate(totalBytes) }}</template>
      </button>
      <template v-if="open">
        <Icon name="chevron-right" :size="12" class="shrink-0 text-subtle" />
        <span class="min-w-0 truncate px-1.5 font-semibold text-text" aria-current="true" data-part="crumb">
          {{ open.label }} · {{ formatEstimate(open.sizeBytes) }}
        </span>
      </template>
      <span class="ml-auto truncate pl-3 text-subtle">{{ t('results.map.hint') }}</span>
    </nav>

    <div
      ref="canvas"
      class="kx-map relative min-h-0 flex-1 overflow-hidden"
      :class="{ 'kx-map-still': still }"
      role="group"
      :aria-label="t('results.map.label')"
      @pointerleave="emit('hover', null)"
    >
      <template v-for="group in frames" :key="group.node.id">
        <div
          class="kx-map-node kx-map-frame"
          :style="group.style"
          :data-frame="group.node.id"
          :data-leaving="group.leaving ? 'true' : undefined"
          :data-hidden="group.hidden ? 'true' : undefined"
          :data-selected="group.selected ? 'true' : undefined"
          @click="emit('inspect', group.node.id)"
          @dblclick="zoom(group.node)"
        >
          <button
            type="button"
            class="kx-map-frame-name text-caption"
            :data-named="group.named ? 'true' : undefined"
            :tabindex="group.named ? 0 : -1"
            :aria-hidden="group.named ? undefined : 'true'"
            :aria-pressed="group.selected"
            @pointermove="emit('hover', group.node.id)"
            @keydown.enter.prevent="pressEnter(group.node.id, group.node)"
          >
            <span class="font-semibold">{{ group.node.label }}</span> {{ group.size }}
          </button>
        </div>
        <div
          v-for="tile in group.tiles"
          :key="`tile:${tile.node.id}`"
          class="kx-map-node"
          :style="tile.style"
          :data-block="tile.node.id"
          :data-leaving="tile.leaving ? 'true' : undefined"
          :data-returning="tile.returning ? 'true' : undefined"
          :data-hidden="group.hidden ? 'true' : undefined"
          :data-selected="tile.selected ? 'true' : undefined"
        >
          <button
            type="button"
            class="kx-map-tile"
            :data-fade="tile.fill"
            :tabindex="group.hidden ? -1 : 0"
            :aria-hidden="group.hidden ? 'true' : undefined"
            :aria-pressed="tile.selected"
            :aria-label="tile.label"
            :title="tile.label"
            @pointermove="emit('hover', tile.node.id)"
            @click="emit('inspect', tile.node.id)"
            @dblclick="zoom(group.node)"
            @keydown.enter.prevent="pressEnter(tile.node.id, group.node)"
          >
            <span v-if="tile.named" class="kx-map-name text-caption font-semibold">{{ tile.node.label }}</span>
            <span v-if="tile.sized" class="kx-map-size text-caption">{{ tile.size }}</span>
          </button>
        </div>
      </template>
    </div>

    <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-caption text-subtle" data-part="legend">
      <span class="inline-flex items-center gap-1.5">
        <i class="kx-map-key" data-fade="included" aria-hidden="true" />{{ t('results.map.legendIn') }}
      </span>
      <span class="inline-flex items-center gap-1.5">
        <i class="kx-map-key" data-fade="excluded" aria-hidden="true" />{{ t('results.map.legendOut') }}
      </span>
      <span v-if="!open">{{ t('results.map.zoomHint') }}</span>
    </div>
  </div>
</template>

<style scoped>
/*
 * Every frame and tile is placed by its own left/top/width/height, so a zoom
 * is those four gliding to their new values on the default spring.
 */
.kx-map-node {
  position: absolute;
  box-sizing: border-box;
  transition:
    left var(--kx-duration-spring) var(--kx-spring),
    top var(--kx-duration-spring) var(--kx-spring),
    width var(--kx-duration-spring) var(--kx-spring),
    height var(--kx-duration-spring) var(--kx-spring),
    opacity 300ms var(--kx-ease),
    visibility 0s;
}
.kx-map-node[data-hidden] {
  visibility: hidden;
  opacity: 0;
  pointer-events: none;
  /* Visible until it has faded out. */
  transition:
    left var(--kx-duration-spring) var(--kx-spring),
    top var(--kx-duration-spring) var(--kx-spring),
    width var(--kx-duration-spring) var(--kx-spring),
    height var(--kx-duration-spring) var(--kx-spring),
    opacity 300ms var(--kx-ease),
    visibility 0s linear var(--kx-duration-spring);
}
/* Moved to the Trash: the tile shrinks away where it was. */
.kx-map-node[data-leaving] {
  opacity: 0;
  transform: scale(0.7);
  pointer-events: none;
  transition:
    transform var(--kx-duration-spring) var(--kx-spring),
    opacity var(--kx-duration-spring) var(--kx-spring);
}
/* Put back by Undo: it grows in again. */
.kx-map-node[data-returning] {
  animation: kx-tile-return var(--kx-duration-spring) var(--kx-spring) backwards;
}
@keyframes kx-tile-return {
  from {
    opacity: 0;
    transform: scale(0.7);
  }
}
/* The selection ring lies over the neighbours. */
.kx-map-node[data-selected]:not(.kx-map-frame) {
  z-index: 2;
}
.kx-map-still .kx-map-node {
  transition: none;
}

.kx-map-frame {
  border-radius: 8px;
  background-color: color-mix(in srgb, var(--kx-tile) 9%, var(--kx-surface));
}
.kx-map-frame[data-selected] {
  box-shadow: 0 0 0 2px var(--kx-accent);
}
.kx-map-frame-name {
  position: absolute;
  top: 2px;
  left: 4px;
  max-width: calc(100% - 8px);
  overflow: hidden;
  padding: 0 3px;
  border: 0;
  border-radius: 4px;
  background: none;
  color: var(--kx-muted);
  text-align: left;
  text-overflow: ellipsis;
  white-space: nowrap;
  opacity: 0;
  pointer-events: none;
  transition: opacity 200ms var(--kx-ease);
}
.kx-map-frame-name[data-named] {
  opacity: 1;
  pointer-events: auto;
}

/* Filled: will be cleaned. */
.kx-map-tile {
  position: relative;
  isolation: isolate;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  box-sizing: border-box;
  width: 100%;
  height: 100%;
  overflow: hidden;
  padding: 5px 7px 0;
  border: 0;
  border-radius: 6px;
  background-color: color-mix(in srgb, var(--kx-tile) 38%, var(--kx-surface));
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--kx-tile) 60%, var(--kx-surface));
  color: var(--kx-text);
  font: inherit;
  text-align: left;
  transition:
    box-shadow 150ms var(--kx-ease),
    transform var(--kx-duration-snap) var(--kx-spring-snap);
}
/* Striped: left out. A layer of its own, so ticking an item cross-fades it. */
.kx-map-tile::before {
  content: '';
  position: absolute;
  inset: 0;
  z-index: -1;
  border-radius: inherit;
  background: repeating-linear-gradient(
    135deg,
    color-mix(in srgb, var(--kx-tile) 20%, var(--kx-surface)) 0 4px,
    var(--kx-surface) 4px 9px
  );
  opacity: 0;
  transition: opacity 250ms var(--kx-ease);
}
.kx-map-tile[data-fade='excluded'] {
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--kx-tile) 45%, var(--kx-surface));
}
.kx-map-tile[data-fade='excluded']::before {
  opacity: 1;
}
/* Hover: a little more of the tile's colour, and a stronger edge. */
.kx-map-tile::after {
  content: '';
  position: absolute;
  inset: 0;
  z-index: -1;
  border-radius: inherit;
  background-color: var(--kx-tile);
  opacity: 0;
  transition: opacity 150ms var(--kx-ease);
}
.kx-map-tile:hover {
  box-shadow: inset 0 0 0 1.5px var(--kx-tile);
}
.kx-map-tile:hover::after {
  opacity: 0.14;
}
.kx-map-tile:active {
  transform: scale(0.985);
}
.kx-map-tile[aria-pressed='true'] {
  box-shadow:
    inset 0 0 0 1px var(--kx-surface),
    0 0 0 2.5px var(--kx-accent);
}
.kx-map-name,
.kx-map-size {
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.kx-map-key {
  width: 14px;
  height: 10px;
  border-radius: 3px;
  background: color-mix(in srgb, var(--kx-map-blue) 38%, var(--kx-surface));
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--kx-map-blue) 60%, var(--kx-surface));
}
.kx-map-key[data-fade='excluded'] {
  background: repeating-linear-gradient(
    135deg,
    color-mix(in srgb, var(--kx-map-blue) 20%, var(--kx-surface)) 0 3px,
    var(--kx-surface) 3px 6px
  );
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--kx-map-blue) 45%, var(--kx-surface));
}

/* Reduced motion: the zoom is instant, and a cleaned tile only fades. */
@media (prefers-reduced-motion: reduce) {
  .kx-map-node[data-leaving] {
    transform: none;
    transition: opacity 120ms linear !important;
  }
  .kx-map-node[data-returning] {
    animation: none !important;
  }
  .kx-map-node:not([data-leaving]),
  .kx-map-node[data-hidden],
  .kx-map-frame-name,
  .kx-map-tile,
  .kx-map-tile::before,
  .kx-map-tile::after {
    transition: none !important;
  }
}
</style>
