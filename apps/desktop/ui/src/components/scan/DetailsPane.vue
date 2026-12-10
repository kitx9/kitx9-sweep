<script setup lang="ts">
import { computed } from 'vue';
import { formatEstimate } from '../../format';
import { t, tp } from '../../i18n';
import { categoryIcon, Icon } from '../icons';
import { groupColor, groupTitle } from '../results/listGroups';
import RevealButton from '../reveal/RevealButton.vue';
import RiskLabel from '../RiskLabel.vue';
import Button from '../ui/Button.vue';
import GroupSummary from './GroupSummary.vue';
import LargestInside from './LargestInside.vue';
import { describeNode, type TreemapNode } from './treemap';

const props = defineProps<{
  /** The inspected item or group; `null` before anything is inspected. */
  node: TreemapNode | null;
}>();

const emit = defineEmits<{
  /** "Include in clean" was changed. */
  toggle: [id: string, included: boolean];
  /** "Look inside" was pressed for a group. */
  open: [id: string];
}>();

const view = computed(() => {
  const node = props.node;
  if (!node) return null;
  const state = describeNode(node);
  const group = (node.children?.length ?? 0) > 0;
  const category = node.category ? groupTitle(node.category) : null;
  return {
    ...state,
    group,
    title: group ? node.label : (node.title ?? node.label),
    subtitle: group
      ? tp('scan.itemCount', state.itemCount)
      : [category, node.kind].filter(Boolean).join(' · '),
    icon: node.category ? categoryIcon(node.category) : ('folder' as const),
    color: node.category ? groupColor(node.category) : 'var(--kx-map-gray)',
    size: formatEstimate(Math.max(0, node.sizeBytes)),
  };
});

/** The facts of one item; a group has none of its own. */
const facts = computed(() => {
  const node = props.node;
  if (!node || view.value?.group) return [];
  return [
    { key: 'last-used', label: t('details.lastUsed'), value: node.lastUsed, mono: false },
    { key: 'project', label: t('details.project'), value: node.project, mono: false },
    { key: 'path', label: t('details.path'), value: view.value?.paths[0], mono: true },
    { key: 'rule', label: t('details.rule'), value: node.rule, mono: true },
  ].filter((fact) => fact.value);
});

/** A "Check first" folder shows what is in it before it is ticked. */
const lookInto = computed(() =>
  !view.value?.group && props.node?.risk === 'user_data' ? props.node.revealPath : undefined,
);

/** Under the box: why it is left out, or that ticking it will be asked about. */
const hint = computed(() => {
  const node = props.node;
  if (!node || !view.value) return null;
  const leftOut = node.note ?? (view.value.locked ? t('results.list.locked') : null);
  if (leftOut) return { part: 'left-out', text: leftOut };
  if (!view.value.group && node.risk === 'user_data') return { part: 'ask-once', text: t('details.askOnce') };
  return null;
});

function onToggle(event: Event): void {
  if (props.node) {
    emit('toggle', props.node.id, (event.target as HTMLInputElement).checked);
  }
}
</script>

<template>
  <aside class="flex min-h-full flex-col px-4 pt-4 pb-3.5" :aria-label="t('details.label')">
    <!-- Keyed by the node, so another item fades in as a whole. -->
    <div v-if="node && view" :key="node.id" class="kx-fade-in flex flex-1 flex-col gap-2.5">
      <header class="flex items-center gap-2.5">
        <span
          class="grid size-8 shrink-0 place-items-center rounded-[8px]"
          :style="{ color: view.color, backgroundColor: `color-mix(in srgb, ${view.color} 14%, transparent)` }"
          aria-hidden="true"
        >
          <Icon :name="view.icon" :size="20" />
        </span>
        <div class="min-w-0">
          <h2 class="text-[14px] leading-[17px] font-semibold wrap-anywhere text-text">{{ view.title }}</h2>
          <p v-if="view.subtitle" class="text-caption text-subtle" data-part="kind">{{ view.subtitle }}</p>
        </div>
      </header>

      <p class="text-figure font-semibold tracking-tight text-text" data-part="size">{{ view.size }}</p>

      <!-- One item: whether it comes back, or that it stays. -->
      <template v-if="!view.group">
        <span
          v-if="view.locked"
          class="inline-flex items-center gap-[5px] self-start rounded-full bg-risk-protected-soft px-2 py-[3px] text-caption font-medium text-text"
          data-part="stays"
        >
          <span class="flex text-risk-protected">
            <Icon :name="node.recent ? 'clock' : 'lock'" :size="12" />
          </span>
          {{ node.recent ? t('details.recent') : t('details.notCleaned') }}
        </span>
        <div v-else-if="node.risk" class="flex self-start" data-part="risk">
          <RiskLabel :risk="node.risk" />
        </div>
      </template>

      <p v-if="node.consequence" class="text-[12px] leading-[17px] text-muted" data-part="consequence">
        {{ node.consequence }}
      </p>

      <GroupSummary v-if="view.group" :node="node" />

      <dl
        v-if="facts.length > 0"
        class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-2.5 gap-y-1 text-caption"
        data-part="facts"
      >
        <template v-for="fact in facts" :key="fact.key">
          <dt class="text-subtle">{{ fact.label }}</dt>
          <dd
            class="wrap-anywhere text-text"
            :class="fact.mono ? 'font-mono text-[10.5px] leading-[14px] select-text' : ''"
            :data-fact="fact.key"
          >
            {{ fact.value }}
          </dd>
        </template>
      </dl>

      <LargestInside v-if="lookInto" :key="lookInto" :path="lookInto" />

      <Button v-if="view.canOpen" size="sm" class="self-start" data-action="look-inside" @click="emit('open', node.id)">
        {{ t('details.lookInside') }}
        <Icon name="chevron-right" :size="14" />
      </Button>
      <RevealButton v-if="node.revealPath" :path="node.revealPath" />

      <label class="mt-auto flex items-start gap-2 border-t border-line pt-2.5">
        <input
          type="checkbox"
          class="mt-0.5"
          :checked="view.excluded !== 'excluded'"
          :indeterminate="view.excluded === 'partly'"
          :disabled="view.locked"
          data-part="include"
          @change="onToggle"
        />
        <span class="flex min-w-0 flex-col">
          <span class="text-body text-text">{{ t('details.include') }}</span>
          <span v-if="hint" class="text-caption text-subtle" :data-part="hint.part">{{ hint.text }}</span>
        </span>
      </label>
    </div>

    <div v-else class="flex flex-1 flex-col items-center justify-center gap-2 px-2 text-center" data-part="empty">
      <span class="flex text-subtle" aria-hidden="true"><Icon name="info" :size="24" /></span>
      <p class="text-[12px] leading-[17px] text-subtle">{{ t('details.empty') }}</p>
    </div>
  </aside>
</template>
