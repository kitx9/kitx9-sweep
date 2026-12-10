<script setup lang="ts">
import { computed } from 'vue';
import type { Risk } from '../../api/types.gen';
import { formatEstimate } from '../../format';
import { t, tp } from '../../i18n';
import { Icon } from '../icons';
import { riskLabelFor } from '../riskLabel';
import { describeNode, type TreemapNode } from './treemap';

const props = defineProps<{
  /** A node with items inside. */
  node: TreemapNode;
}>();

const RISKS: Risk[] = ['regenerable', 'redownload', 'user_data'];

const total = (nodes: TreemapNode[]) => nodes.reduce((sum, n) => sum + Math.max(0, n.sizeBytes), 0);

const items = computed(() =>
  (props.node.children ?? []).map((child) => ({ child, state: describeNode(child) })),
);

const included = computed(() => {
  const picked = items.value.filter((i) => i.state.excluded !== 'excluded').map((i) => i.child);
  return { count: picked.length, bytes: total(picked) };
});

const share = computed(() => {
  const all = total(props.node.children ?? []);
  return all > 0 ? Math.min(100, (included.value.bytes / all) * 100) : 0;
});

/** One row per risk level among the items that can be cleaned, then the rest. */
const rows = computed(() => {
  const open = items.value.filter((i) => !i.state.locked).map((i) => i.child);
  const locked = items.value.filter((i) => i.state.locked).map((i) => i.child);
  const byRisk = RISKS.map((risk) => {
    const label = riskLabelFor(risk)!;
    return {
      id: risk as string,
      icon: label.icon,
      iconClass: label.iconClass,
      text: t(label.key),
      nodes: open.filter((n) => n.risk === risk),
    };
  });
  const stays = {
    id: 'locked',
    icon: 'lock' as const,
    iconClass: 'text-risk-protected',
    text: t('details.notCleaned'),
    nodes: locked,
  };
  return [...byRisk, stays]
    .filter((row) => row.nodes.length > 0)
    .map(({ nodes, ...row }) => ({ ...row, count: nodes.length, bytes: total(nodes) }));
});
</script>

<template>
  <div class="flex flex-col gap-2.5" data-part="group-summary">
    <!-- How much of the group is ticked. -->
    <div class="flex flex-col gap-1.5">
      <div class="h-1 overflow-hidden rounded-full bg-surface-3" aria-hidden="true">
        <div
          class="h-full rounded-full bg-accent transition-[width] duration-spring ease-spring"
          :style="{ width: `${share}%` }"
        />
      </div>
      <p class="text-caption text-muted" data-part="group-included">
        {{
          included.count > 0
            ? t('details.group.selected', {
                size: formatEstimate(included.bytes),
                count: included.count,
                total: items.length,
              })
            : t('details.group.noneSelected')
        }}
      </p>
    </div>

    <ul v-if="rows.length > 0" class="list-none text-caption" data-part="breakdown">
      <li
        v-for="row in rows"
        :key="row.id"
        class="flex items-start gap-1.5 border-t border-line py-1.5"
        :data-row="row.id"
      >
        <span class="flex h-[14px] shrink-0 items-center" :class="row.iconClass">
          <Icon :name="row.icon" :size="12" />
        </span>
        <span class="flex min-w-0 flex-1 flex-col">
          <span class="text-text">{{ row.text }}</span>
          <span class="text-subtle">{{ tp('scan.itemCount', row.count) }}</span>
        </span>
        <span class="shrink-0 text-muted tabular-nums">{{ formatEstimate(row.bytes) }}</span>
      </li>
    </ul>
  </div>
</template>
