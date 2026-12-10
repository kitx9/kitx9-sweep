<script setup lang="ts">
// The disk at a glance: what is used, how much of that the last scan found
// cleanable, and what is free.
import { HardDrive } from 'lucide-vue-next';
import { computed } from 'vue';
import type { DiskSpace } from '../../api/consumer';
import type { LatestScanView } from '../../api/types.gen';
import { formatSize } from '../../format';
import { t, tp } from '../../i18n';

const DAY_MS = 86_400_000;

const props = defineProps<{
  disk: DiskSpace;
  /** `null` before the first scan. */
  lastScan: LatestScanView | null;
}>();

/** A Windows drive has a name people know (`C:\`); a mount path does not. */
const name = computed(() => {
  const mount = props.disk.mount.trim();
  return mount && !mount.startsWith('/') ? mount : t('smartScan.disk.title');
});

const used = computed(() => Math.max(0, props.disk.total_bytes - props.disk.free_bytes));
const cleanable = computed(() => Math.min(used.value, props.lastScan?.totals.bytes_reclaimable ?? 0));

const when = computed(() => {
  if (!props.lastScan) return '';
  const days = Math.max(0, Math.floor((Date.now() - props.lastScan.created_at) / DAY_MS));
  return days === 0 ? t('results.project.today') : tp('results.project.daysAgo', days);
});

const legend = computed(() => ({
  used: t('smartScan.disk.legend.used', { size: formatSize(used.value) }),
  cleanable: t('smartScan.disk.legend.cleanable', { size: formatSize(cleanable.value), when: when.value }),
  free: t('smartScan.disk.legend.free', { size: formatSize(props.disk.free_bytes) }),
}));

const barLabel = computed(() =>
  [legend.value.used, cleanable.value > 0 ? legend.value.cleanable : null, legend.value.free]
    .filter(Boolean)
    .join(', '),
);

function share(bytes: number): string {
  return `${(Math.min(1, bytes / props.disk.total_bytes) * 100).toFixed(1)}%`;
}

const HATCH =
  'repeating-linear-gradient(135deg, var(--kx-accent) 0 3px, color-mix(in srgb, var(--kx-accent) 45%, transparent) 3px 6px)';
</script>

<template>
  <section class="flex flex-col gap-2.5 rounded-card border border-line bg-surface px-4 py-3.5" data-part="disk-space">
    <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
      <HardDrive class="size-4 shrink-0 text-muted" :stroke-width="1.75" aria-hidden="true" />
      <h2 class="mr-auto text-body font-semibold text-text">{{ name }}</h2>
      <p class="text-body text-muted tabular-nums" data-part="disk-free">
        {{ t('smartScan.disk.free', { free: formatSize(disk.free_bytes), total: formatSize(disk.total_bytes) }) }}
      </p>
    </div>
    <div class="flex h-2 overflow-hidden rounded-full bg-surface-3" role="img" :aria-label="barLabel">
      <div class="h-full bg-subtle" :style="{ width: share(used - cleanable) }" data-segment="used" />
      <div
        v-if="cleanable > 0"
        class="h-full"
        :style="{ width: share(cleanable), backgroundImage: HATCH }"
        data-segment="cleanable"
      />
    </div>
    <ul class="flex list-none flex-wrap gap-x-4 gap-y-1 text-caption text-muted" data-part="disk-legend" aria-hidden="true">
      <li class="flex items-center gap-1.5">
        <span class="size-2 shrink-0 rounded-[2px] bg-subtle" />{{ legend.used }}
      </li>
      <li v-if="cleanable > 0" class="flex items-center gap-1.5" data-legend="cleanable">
        <span class="size-2 shrink-0 rounded-[2px]" :style="{ backgroundImage: HATCH }" />{{ legend.cleanable }}
      </li>
      <li class="flex items-center gap-1.5">
        <span class="size-2 shrink-0 rounded-[2px] bg-surface-3" />{{ legend.free }}
      </li>
    </ul>
  </section>
</template>
