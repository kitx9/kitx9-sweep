<script setup lang="ts">
import { computed } from 'vue';
import { t } from '../../i18n';
import { formatEstimate, formatSize } from '../../format';
import type { Segment, SegmentTone } from './types';

const props = withDefaults(
  defineProps<{
    segments: Segment[];
    /**
     * The whole the bar stands for, in bytes (for example the disk size).
     * Space no segment covers stays as an empty track and is never labelled,
     * since the engine did not name it. When the segments add up to more,
     * their sum is used.
     */
    total: number;
    /** What the bar shows, read out before the values. */
    label?: string;
    /** Show the total after the legend. */
    showTotal?: boolean;
  }>(),
  { label: undefined, showTotal: false },
);

const TONE_CLASS: Record<SegmentTone, string> = {
  muted: 'bg-fill-muted',
  accent: 'bg-accent',
  pending: 'bg-pending-solid',
  free: 'bg-fill-free',
  danger: 'bg-danger-solid',
  ok: 'bg-ok-solid',
  'chart-1': 'bg-chart-1',
  'chart-2': 'bg-chart-2',
  'chart-3': 'bg-chart-3',
  'chart-4': 'bg-chart-4',
  'chart-5': 'bg-chart-5',
};
const SERIES: SegmentTone[] = ['chart-1', 'chart-2', 'chart-3', 'chart-4', 'chart-5'];

const rows = computed(() =>
  props.segments.map((segment, index) => {
    const bytes = Math.max(0, segment.bytes);
    return {
      ...segment,
      bytes,
      toneClass: TONE_CLASS[segment.tone ?? SERIES[index % SERIES.length]],
      size: formatEstimate(bytes, segment.estimate === true),
    };
  }),
);

const sum = computed(() => rows.value.reduce((acc, row) => acc + row.bytes, 0));
const scale = computed(() => Math.max(props.total, sum.value));

const drawn = computed(() =>
  scale.value > 0
    ? rows.value
        .filter((row) => row.bytes > 0)
        .map((row) => ({ ...row, share: (row.bytes / scale.value) * 100 }))
    : [],
);

const ariaLabel = computed(() => {
  const parts =
    rows.value.length === 0
      ? [t('ui.segmentedBar.empty')]
      : rows.value.map((row) => t('ui.segmentedBar.label', { label: row.label, size: row.size }));
  if (props.showTotal) {
    parts.push(t('ui.segmentedBar.total', { size: formatSize(props.total) }));
  }
  return props.label ? `${props.label}. ${parts.join(', ')}` : parts.join(', ');
});
</script>

<template>
  <figure class="flex flex-col gap-3">
    <div
      role="img"
      :aria-label="ariaLabel"
      class="flex h-2.5 w-full gap-px overflow-hidden rounded-full bg-surface-2"
      data-part="bar"
    >
      <span
        v-for="row in drawn"
        :key="row.key"
        :data-key="row.key"
        class="h-full min-w-0.5 first:rounded-l-full last:rounded-r-full"
        :class="row.toneClass"
        :style="{ width: `${row.share}%` }"
      />
    </div>
    <!-- The bar carries the full text for screen readers; the legend repeats it visually. -->
    <figcaption aria-hidden="true">
      <ul class="flex flex-wrap gap-x-5 gap-y-1.5 text-caption" data-part="legend">
        <li v-for="row in rows" :key="row.key" class="flex items-center gap-1.5">
          <span class="size-2 shrink-0 rounded-full" :class="row.toneClass" />
          <span class="text-muted">{{ row.label }}</span>
          <span class="font-medium text-text tabular-nums">{{ row.size }}</span>
        </li>
        <li v-if="showTotal" class="ml-auto text-muted tabular-nums" data-part="total">
          {{ t('ui.segmentedBar.total', { size: formatSize(total) }) }}
        </li>
      </ul>
    </figcaption>
  </figure>
</template>
