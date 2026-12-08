<script setup lang="ts">
import { ChevronRight } from 'lucide-vue-next';
import { computed, shallowRef, watch, type CSSProperties } from 'vue';
import { formatSize } from '../../format';
import { t, tp } from '../../i18n';
import { describeNode, type MapColor, type TreemapNode } from './treemap';
import { squarify, type Rect } from './squarify';

const props = defineProps<{
  nodes: TreemapNode[];
  /** The inspected block. The page sets it from `inspect`. */
  selectedId?: string | null;
}>();

const emit = defineEmits<{
  /** A block was clicked, or Enter was pressed on it. */
  inspect: [id: string];
  /** A group was opened with a double-click or Enter. */
  open: [id: string];
}>();

/**
 * The group whose children the map shows; `null` at the top level. The map
 * sets it itself when a group is opened. A page can open one from outside
 * (the Details pane's "Look inside") through `v-model:open-id`.
 */
const openId = defineModel<string | null>('openId', { default: null });

/* Block colours are the `--kx-map-*` tokens; the fallbacks stand in until
   style.css defines them. Text on orange and teal is dark for contrast. */
const ON_LIGHT = 'var(--kx-map-ink, #ffffff)';
const ON_DARK = 'var(--kx-map-ink-dark, #1d1d1f)';
const PALETTE: Record<MapColor, { fill: string; ink: string }> = {
  blue: { fill: 'var(--kx-map-blue, #0a84ff)', ink: ON_LIGHT },
  green: { fill: 'var(--kx-map-green, #30d158)', ink: ON_LIGHT },
  orange: { fill: 'var(--kx-map-orange, #ff9f0a)', ink: ON_DARK },
  pink: { fill: 'var(--kx-map-pink, #ff375f)', ink: ON_LIGHT },
  purple: { fill: 'var(--kx-map-purple, #bf5af2)', ink: ON_LIGHT },
  teal: { fill: 'var(--kx-map-teal, #40c8e0)', ink: ON_DARK },
  gray: { fill: 'var(--kx-map-gray, #8e8e93)', ink: ON_LIGHT },
};
/** Blocks without a colour take these, in the order of the design's series. */
const SERIES: MapColor[] = ['blue', 'orange', 'pink', 'teal', 'gray', 'purple'];

/** Blocks are placed in percent of this rect, so the map never measures itself; only its shape matters. */
const CANVAS: Rect = { x: 0, y: 0, width: 720, height: 392 };
const percent = (part: number, whole: number): string => `${(part / whole) * 100}%`;
/** Blocks rise in one after another: 40 ms apart, up to 10 of them. */
const STAGGER_MS = 40;
const STAGGER_STEPS = 9;

/** Every node by id, with the id of the group that holds it (`null` at the top level). */
const index = computed(() => {
  const byId = new Map<string, { node: TreemapNode; parent: string | null }>();
  const walk = (list: TreemapNode[], parent: string | null) => {
    for (const node of list) {
      byId.set(node.id, { node, parent });
      walk(node.children ?? [], node.id);
    }
  };
  walk(props.nodes, null);
  return byId;
});

/** The open groups, from the top level down to the one `id` names. An id that is not an openable group opens nothing. */
function trailFor(id: string | null): TreemapNode[] {
  const trail: TreemapNode[] = [];
  let entry = id === null ? undefined : index.value.get(id);
  while (entry && describeNode(entry.node).canOpen) {
    trail.unshift(entry.node);
    entry = entry.parent === null ? undefined : index.value.get(entry.parent);
  }
  return trail;
}

/** The blocks a level shows, in the order the map lays them out: groups first, then single items, largest first in each. */
function levelFor(id: string | null) {
  const trail = trailFor(id);
  const level = trail[trail.length - 1]?.children ?? props.nodes;
  return level
    .map((node) => ({ node, group: describeNode(node).canOpen, size: Math.max(0, node.sizeBytes) }))
    .sort((a, b) => Number(b.group) - Number(a.group) || b.size - a.size)
    .map((entry, position) => ({ ...entry, position }));
}

function layoutFor(id: string | null) {
  return squarify(
    levelFor(id).map(({ node, position }) => ({ ...node, size: node.sizeBytes, position })),
    CANVAS,
  );
}

const trail = computed(() => trailFor(openId.value));
const totalBytes = computed(() => props.nodes.reduce((sum, node) => sum + node.sizeBytes, 0));

const blocks = computed(() =>
  layoutFor(openId.value).map((rect, place) => {
    const { node } = rect;
    const state = describeNode(node);
    const color = PALETTE[node.colorToken ?? SERIES[node.position % SERIES.length]];
    const count = node.children?.length ?? 0;
    const size = `~${formatSize(Math.max(0, node.sizeBytes))}`;
    const selected = props.selectedId === node.id;
    const path = state.paths[0];
    return {
      node,
      selected,
      fade: state.excluded,
      cellStyle: {
        left: percent(rect.x, CANVAS.width),
        top: percent(rect.y, CANVAS.height),
        width: percent(rect.width, CANVAS.width),
        height: percent(rect.height, CANVAS.height),
        zIndex: selected ? 2 : 1,
        '--kx-stagger': `${Math.min(place, STAGGER_STEPS) * STAGGER_MS}ms`,
      },
      // The stylesheet thins the fill out by `fade`; without that, it is the full colour.
      blockStyle: { '--kx-block-fill': color.fill, '--kx-block-ink': color.ink },
      // A group says how much is inside and how to open it; an item shows where it is.
      sub: state.canOpen ? `${tp('scan.itemCount', count)} · ${t('treemap.openHint')}` : (path ?? ''),
      subIsPath: !state.canOpen && path !== undefined,
      size,
      ariaLabel: [
        node.label,
        size,
        state.canOpen ? tp('scan.itemCount', count) : null,
        state.excluded === 'excluded' ? t('treemap.leftOut') : null,
      ]
        .filter(Boolean)
        .join(', '),
    };
  }),
);

/** The group that is being opened, and the place its block had in the level above. */
const expanding = shallowRef<{ id: string; style: CSSProperties } | null>(null);

watch(openId, (id, previous) => {
  const now = trailFor(id);
  const before = trailFor(previous);

  // One group was opened: its block grows into the whole map before its children rise.
  const group =
    now.length === before.length + 1 && before.every((open, i) => open === now[i])
      ? now[now.length - 1]
      : undefined;
  const above = group && layoutFor(previous).find((rect) => rect.node.id === group.id);
  if (group && above) {
    const { fill } = PALETTE[group.colorToken ?? SERIES[above.node.position % SERIES.length]];
    expanding.value = {
      id: group.id,
      style: {
        backgroundColor: fill,
        '--from-left': percent(above.x, CANVAS.width),
        '--from-top': percent(above.y, CANVAS.height),
        '--from-width': percent(above.width, CANVAS.width),
        '--from-height': percent(above.height, CANVAS.height),
      },
    };
  } else {
    expanding.value = null;
  }

  // Like the prototype, opening a group inspects its largest block. Going back
  // up inspects the group that was open, or the one it sits in when the map
  // jumped further up.
  const level = levelFor(id);
  let again: TreemapNode | undefined = before[before.length - 1];
  while (again && !level.some(({ node }) => node === again)) {
    const parent: string | null | undefined = index.value.get(again.id)?.parent;
    again = parent == null ? undefined : index.value.get(parent)?.node;
  }
  const target =
    again ??
    level.reduce((largest, entry) => (entry.size > largest.size ? entry : largest), level[0])
      ?.node;
  if (target) {
    emit('inspect', target.id);
  }
});

function openBlock(node: TreemapNode): void {
  if (describeNode(node).canOpen) {
    emit('open', node.id);
    openId.value = node.id;
  }
}

/** Enter inspects the block and opens it when it is a group; a double-click only opens. */
function pressEnter(node: TreemapNode): void {
  emit('inspect', node.id);
  openBlock(node);
}
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-col gap-2.5">
    <nav :aria-label="t('treemap.levelLabel')" class="flex min-h-6 items-center gap-1 text-caption">
      <button
        type="button"
        class="shrink-0 rounded-control px-1.5 py-0.5"
        :class="
          trail.length === 0
            ? 'font-semibold text-text'
            : 'font-medium text-accent hover:bg-surface-3'
        "
        :aria-current="trail.length === 0 ? 'true' : undefined"
        data-part="crumb-root"
        @click="openId = null"
      >
        {{ t('treemap.all') }} · ~{{ formatSize(totalBytes) }}
      </button>
      <template v-for="group in trail" :key="group.id">
        <ChevronRight class="size-3 shrink-0 text-subtle" :stroke-width="1.75" aria-hidden="true" />
        <button
          type="button"
          class="shrink-0 rounded-control px-1.5 py-0.5"
          :class="
            group === trail[trail.length - 1]
              ? 'font-semibold text-text'
              : 'font-medium text-accent hover:bg-surface-3'
          "
          :aria-current="group === trail[trail.length - 1] ? 'true' : undefined"
          data-part="crumb"
          @click="openId = group.id"
        >
          {{ group.label }}
        </button>
      </template>
      <span class="ml-auto truncate text-subtle" data-part="hint">
        {{ trail.length === 0 ? t('treemap.hint') : t('treemap.hintInside') }}
      </span>
    </nav>

    <div class="relative min-h-96 min-w-0 flex-1 rounded-card border border-line bg-surface-2">
      <div class="absolute inset-1" role="group" :aria-label="t('treemap.label')">
        <!-- The block of the group being opened, growing from its place to the whole map. -->
        <div
          v-if="expanding"
          :key="expanding.id"
          class="kx-treemap-ghost"
          :style="expanding.style"
          aria-hidden="true"
        />
        <div
          v-for="block in blocks"
          :key="block.node.id"
          class="kx-treemap-cell"
          :style="block.cellStyle"
          :data-block="block.node.id"
        >
          <button
            type="button"
            class="kx-treemap-block rounded-card"
            :style="block.blockStyle"
            :data-fade="block.fade"
            :aria-pressed="block.selected"
            :aria-label="block.ariaLabel"
            :title="block.ariaLabel"
            @click="emit('inspect', block.node.id)"
            @dblclick="openBlock(block.node)"
            @keydown.enter.prevent="pressEnter(block.node)"
          >
            <span class="kx-treemap-text min-w-0">
              <span class="kx-treemap-name text-body">{{ block.node.label }}</span>
              <span
                v-if="block.sub"
                class="kx-treemap-sub text-caption opacity-80"
                :class="block.subIsPath ? 'font-mono' : ''"
              >
                {{ block.sub }}
              </span>
            </span>
            <span class="kx-treemap-size text-base">{{ block.size }}</span>
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
/*
 * Blocks stagger in, and glide to a new place when the data moves them. This
 * is data drawing, so it may take longer than UI chrome motion.
 */
.kx-treemap-cell {
  position: absolute;
  box-sizing: border-box;
  padding: 3px;
  /* What a block shows depends on its own size, not on the window's. */
  container-type: size;
  animation: kx-treemap-rise 320ms var(--kx-ease-out) backwards;
  animation-delay: var(--kx-stagger, 0ms);
  transition:
    left 450ms var(--kx-ease-out),
    top 450ms var(--kx-ease-out),
    width 450ms var(--kx-ease-out),
    height 450ms var(--kx-ease-out);
}

@keyframes kx-treemap-rise {
  from {
    opacity: 0;
    transform: translateY(8px);
  }
}

.kx-treemap-block {
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  box-sizing: border-box;
  width: 100%;
  height: 100%;
  padding: 12px 14px;
  overflow: hidden;
  border: 0;
  font: inherit;
  text-align: left;
  background-color: var(--kx-block-fill);
  color: var(--kx-block-ink);
  transition:
    background-color 200ms var(--kx-ease),
    color 200ms var(--kx-ease),
    filter 150ms var(--kx-ease),
    transform 150ms var(--kx-ease-out);
}
/* Left out: the colour thins out into the map and the label turns grey, so it stays readable. */
.kx-treemap-block[data-fade='partly'] {
  background-color: color-mix(in srgb, var(--kx-block-fill) 70%, var(--kx-surface-2));
}
.kx-treemap-block[data-fade='excluded'] {
  background-color: color-mix(in srgb, var(--kx-block-fill) 30%, var(--kx-surface-2));
  color: var(--kx-muted);
}
.kx-treemap-block:hover {
  filter: brightness(1.06);
}
.kx-treemap-block:active {
  transform: scale(0.98);
}
.kx-treemap-block[aria-pressed='true'] {
  box-shadow: 0 0 0 2px var(--kx-accent);
}

.kx-treemap-text {
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.kx-treemap-name,
.kx-treemap-sub {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.kx-treemap-name {
  font-weight: 600;
}
.kx-treemap-size {
  font-weight: 600;
  letter-spacing: -0.01em;
  white-space: nowrap;
}

/*
 * A small block drops what does not fit: where it is, then its name, then its
 * size (smaller first). The sizes are measured: "~1.04 GB" is 67 px at 15 px
 * and 51 px at 11 px, plus 18 px of the narrower padding.
 */
@container (max-width: 99px) or (max-height: 69px) {
  .kx-treemap-block {
    padding: 8px 9px;
  }
}
@container (max-width: 149px) or (max-height: 75px) {
  .kx-treemap-sub {
    display: none;
  }
}
@container (max-width: 84px) {
  .kx-treemap-size {
    font-size: 11px;
    line-height: 14px;
  }
}
@container (max-width: 63px) or (max-height: 53px) {
  .kx-treemap-name {
    display: none;
  }
}
@container (max-width: 68px) or (max-height: 35px) {
  .kx-treemap-size {
    display: none;
  }
}
/* The size of a big block is a figure: the 22 px step of the type scale. */
@container (min-width: 220px) and (min-height: 140px) {
  .kx-treemap-size {
    font-size: 22px;
    line-height: 28px;
  }
}

/* The block of a group being opened grows into the whole map, then fades under its children. */
.kx-treemap-ghost {
  position: absolute;
  z-index: 0;
  border-radius: 10px;
  opacity: 0;
  animation: kx-treemap-expand 420ms var(--kx-ease-out);
}
@keyframes kx-treemap-expand {
  from {
    left: var(--from-left);
    top: var(--from-top);
    width: var(--from-width);
    height: var(--from-height);
    opacity: 1;
  }
  90% {
    opacity: 1;
  }
  to {
    left: 0;
    top: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
  }
}

@media (prefers-reduced-motion: reduce) {
  .kx-treemap-cell,
  .kx-treemap-block,
  .kx-treemap-ghost {
    animation: none !important;
    transition: none !important;
  }
}
</style>
