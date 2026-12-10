<script setup lang="ts">
import { FileText, FolderCode, Hammer, Package } from 'lucide-vue-next';
import { computed, onMounted, onUnmounted, ref } from 'vue';
import { RouterLink, useRouter } from 'vue-router';
import { diskSpace, type DiskSpace } from '../../api/consumer';
import { getOverview } from '../../api/system';
import type { LatestScanView } from '../../api/types.gen';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { t } from '../../i18n';
import Badge from '../ui/Badge.vue';
import DiskSpaceCard from './DiskSpaceCard.vue';

const router = useRouter();
const flow = useCleanFlow();

const disk = ref<DiskSpace | null>(null);
const lastScan = ref<LatestScanView | null>(null);
let disposed = false;

const hasLastResults = computed(() => flow.state.phase === 'results');

const highlights = [
  { key: 'caches', icon: Package, isNew: false },
  { key: 'builds', icon: Hammer, isNew: false },
  /** Marked new for one release. */
  { key: 'projects', icon: FolderCode, isNew: true },
  { key: 'logs', icon: FileText, isNew: false },
] as const;

async function loadDiskSpace(): Promise<void> {
  try {
    const info = await diskSpace();
    if (disposed) {
      return;
    }
    disk.value = info;
    flow.setDisk(info);
  } catch {
    if (disposed) {
      return;
    }
    disk.value = null;
    flow.setDisk(null);
  }
}

/** What the last scan found, for the disk bar. Without it the bar has no such segment. */
async function loadLastScan(): Promise<void> {
  try {
    const overview = await getOverview();
    if (!disposed) {
      lastScan.value = overview?.latest_scan ?? null;
    }
  } catch {
    // The card still shows used and free space.
  }
}

function startScan(): void {
  flow.reset();
  flow.setPhase('scanning');
  void router.push('/scanning');
}

onMounted(() => {
  void loadDiskSpace();
  void loadLastScan();
});

onUnmounted(() => {
  disposed = true;
});
</script>

<template>
  <div
    class="flex h-full min-h-0 flex-col overflow-y-auto px-8 py-5 sm:px-10 sm:py-6"
    data-view="smart-scan"
  >
    <div class="mx-auto flex w-full max-w-3xl flex-1 flex-col gap-5">
      <header class="flex flex-col gap-1">
        <h1 class="text-title font-bold tracking-tight text-text">{{ t('smartScan.title') }}</h1>
        <p class="max-w-xl text-[14px] leading-5 text-muted">{{ t('smartScan.subtitle') }}</p>
      </header>

      <DiskSpaceCard v-if="disk && disk.total_bytes > 0" :disk="disk" :last-scan="lastScan" />

      <ul class="grid list-none grid-cols-2 gap-2.5 min-[720px]:grid-cols-4" data-part="highlights">
        <li
          v-for="item in highlights"
          :key="item.key"
          class="flex flex-col gap-1.5 rounded-card border bg-surface p-3"
          :class="item.isNew ? 'border-accent' : 'border-line'"
          :data-highlight="item.key"
        >
          <span class="flex items-center gap-1.5">
            <component :is="item.icon" class="size-4 shrink-0 text-muted" :stroke-width="1.75" aria-hidden="true" />
            <Badge v-if="item.isNew" tone="accent" data-part="new-badge">{{ t('smartScan.newBadge') }}</Badge>
          </span>
          <span class="text-body font-semibold text-text">{{ t(`smartScan.highlights.${item.key}`) }}</span>
          <span class="text-caption text-muted">{{ t(`smartScan.highlights.${item.key}Hint`) }}</span>
        </li>
      </ul>

      <div class="flex flex-1 flex-col items-center justify-center gap-3 py-2">
        <button
          type="button"
          data-action="scan"
          class="flex size-[100px] shrink-0 items-center justify-center rounded-full bg-accent text-[17px] font-semibold text-accent-fg transition-[background-color,transform] duration-150 ease-native select-none hover:scale-[1.03] hover:bg-accent-hover active:scale-[0.97] motion-reduce:hover:scale-100 motion-reduce:active:scale-100"
          @click="startScan"
        >
          {{ t('smartScan.scanButton') }}
        </button>

        <p class="text-center text-caption text-muted">
          {{ t('smartScan.scanHint') }}
        </p>

        <RouterLink
          v-if="hasLastResults"
          to="/results"
          data-action="last-results"
          class="text-caption font-medium text-accent hover:underline"
        >
          {{ t('smartScan.seeLastResults') }}
        </RouterLink>
      </div>
    </div>
  </div>
</template>
