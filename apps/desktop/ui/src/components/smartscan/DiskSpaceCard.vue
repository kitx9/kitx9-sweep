<script setup lang="ts">
// The disk at a glance: what is used, how much of that is cleanable (found by
// the last scan, or found so far by the running one), and what is available.
import { computed } from 'vue';
import type { DiskSpace } from '../../api/consumer';
import type { LatestScanView } from '../../api/types.gen';
import { formatSize } from '../../format';
import { t, tp } from '../../i18n';
import { Icon } from '../icons';

const DAY_MS = 86_400_000;

const props = defineProps<{
  disk: DiskSpace;
  /** `null` before the first scan. */
  lastScan?: LatestScanView | null;
  /** Bytes the running scan has found; replaces the last scan's figure. */
  foundSoFar?: number | null;
}>();

/** A Windows drive has a name people know (`C:\`); a mount path does not. */
const name = computed(() => {
  const mount = props.disk.mount.trim();
  return mount && !mount.startsWith('/') ? mount : t('smartScan.disk.title');
});

const scanning = computed(() => props.foundSoFar != null);
const used = computed(() => Math.max(0, props.disk.total_bytes - props.disk.free_bytes));
const cleanable = computed(() =>
  Math.min(used.value, props.foundSoFar ?? props.lastScan?.totals.bytes_reclaimable ?? 0),
);

const when = computed(() => {
  if (!props.lastScan) return '';
  const days = Math.max(0, Math.floor((Date.now() - props.lastScan.created_at) / DAY_MS));
  return days === 0 ? t('results.project.today') : tp('results.project.daysAgo', days);
});

const legend = computed(() => ({
  used: t('smartScan.disk.legend.used', { size: formatSize(used.value) }),
  cleanable: scanning.value
    ? t('smartScan.disk.legend.found', { size: formatSize(cleanable.value) })
    : t('smartScan.disk.legend.cleanable', { size: formatSize(cleanable.value), when: when.value }),
  free: t('smartScan.disk.legend.free', { size: formatSize(props.disk.free_bytes) }),
}));

const showCleanable = computed(() => cleanable.value > 0);

const barLabel = computed(() =>
  [legend.value.used, showCleanable.value ? legend.value.cleanable : null, legend.value.free]
    .filter(Boolean)
    .join(', '),
);

function share(bytes: number): string {
  return `${(Math.min(1, bytes / props.disk.total_bytes) * 100).toFixed(1)}%`;
}

const HATCH =
  'repeating-linear-gradient(135deg, var(--kx-accent) 0 3px, color-mix(in srgb, var(--kx-accent) 55%, var(--kx-surface)) 3px 6px)';
</script>

<template>
  <section class="rounded-card border border-line bg-surface px-3.5 pt-3 pb-[11px]" data-part="disk-space">
    <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
      <Icon name="hard-drive" class="shrink-0 text-subtle" />
      <h2 class="mr-auto text-body font-semibold text-text">{{ name }}</h2>
      <p class="text-body text-muted tabular-nums" data-part="disk-free">
        {{ t('smartScan.disk.available', { free: formatSize(disk.free_bytes), total: formatSize(disk.total_bytes) }) }}
      </p>
    </div>
    <div class="mt-2.5 mb-2 flex h-2 overflow-hidden rounded-full bg-surface-3" role="img" :aria-label="barLabel">
      <div
        class="h-full bg-subtle/55 transition-[width] duration-draw ease-native-out"
        :style="{ width: share(used - cleanable) }"
        data-segment="used"
      />
      <div
        v-if="showCleanable"
        class="h-full transition-[width] duration-draw ease-native-out"
        :style="{ width: share(cleanable), backgroundImage: HATCH }"
        data-segment="cleanable"
      />
    </div>
    <ul class="flex list-none flex-wrap gap-x-3.5 gap-y-1 text-caption text-muted tabular-nums" data-part="disk-legend" aria-hidden="true">
      <li class="flex items-center gap-[5px]">
        <span class="size-2 shrink-0 rounded-[2px] bg-subtle/55" />{{ legend.used }}
      </li>
      <li v-if="showCleanable" class="flex items-center gap-[5px]" data-legend="cleanable">
        <span class="size-2 shrink-0 rounded-[2px]" :style="{ backgroundImage: HATCH }" />{{ legend.cleanable }}
      </li>
      <li class="flex items-center gap-[5px]">
        <span class="size-2 shrink-0 rounded-[2px] bg-surface-3" />{{ legend.free }}
      </li>
    </ul>
  </section>
</template>
