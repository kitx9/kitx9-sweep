<script setup lang="ts">
// The home screen: the disk, one Scan button, and what a scan looks at.
import { computed, onMounted, onUnmounted, ref } from 'vue';
import { RouterLink, useRouter } from 'vue-router';
import { diskSpace, lastScan, type DiskSpace } from '../../api/consumer';
import { getOverview } from '../../api/system';
import type { ItemView, LatestScanView } from '../../api/types.gen';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { useToolbarText } from '../../composables/useToolbar';
import { t } from '../../i18n';
import CategoryList from './CategoryList.vue';
import DiskSpaceCard from './DiskSpaceCard.vue';
import ScanColumn from './ScanColumn.vue';
import ScanOrb from './ScanOrb.vue';
import { lastScanRows } from './categories';
import { scanWhen } from './when';

const router = useRouter();
const flow = useCleanFlow();

/** `undefined` until read, `null` when the disk cannot be read. Starts from
 * what the app already knows, so the column does not jump on the way back. */
const disk = ref<DiskSpace | null | undefined>(flow.state.disk ?? undefined);
/** `undefined` until read, `null` before the first scan. */
const latest = ref<LatestScanView | null | undefined>(undefined);
/** The items of the saved scan, for the size on each row. */
const items = ref<ItemView[] | null>(null);
let disposed = false;

const hasLastResults = computed(() => flow.state.phase === 'results');
const firstRun = computed(() => latest.value === null);
const rows = computed(() => lastScanRows(items.value));

useToolbarText(() => {
  if (latest.value === undefined) return {};
  return {
    subtitle: latest.value
      ? t('smartScan.lastScan', { when: scanWhen(latest.value.created_at) })
      : t('smartScan.notScanned'),
  };
});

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

/** When the last scan ran and what it found. Without an answer the screen
 * simply says nothing about it. */
async function loadLastScan(): Promise<void> {
  try {
    const overview = await getOverview();
    if (disposed || !overview) {
      return;
    }
    latest.value = overview.latest_scan ?? null;
    if (!latest.value) {
      return;
    }
    const saved = await lastScan();
    if (!disposed) {
      items.value = saved?.items ?? null;
    }
  } catch {
    // The card still shows used and available space, the list what is scanned.
  }
}

function startScan(): void {
  flow.reset();
  flow.setPhase('scanning');
  void router.push('/scanning');
}

/** ⌘R scans (Ctrl+R elsewhere), unless a sheet is open. */
function onKeydown(event: KeyboardEvent): void {
  if (event.key.toLowerCase() !== 'r' || !(event.metaKey || event.ctrlKey) || event.shiftKey || event.altKey) {
    return;
  }
  event.preventDefault();
  if (!event.repeat && !document.querySelector('[role="dialog"]')) {
    startScan();
  }
}

onMounted(() => {
  window.addEventListener('keydown', onKeydown);
  void loadDiskSpace();
  void loadLastScan();
});

onUnmounted(() => {
  disposed = true;
  window.removeEventListener('keydown', onKeydown);
});
</script>

<template>
  <ScanColumn data-view="smart-scan">
    <template #disk>
      <DiskSpaceCard v-if="disk && disk.total_bytes > 0" :disk="disk" :last-scan="latest" />
      <!-- Holds the card's place while the disk is read, so the button does not move. -->
      <div v-else-if="disk === undefined" class="h-[83px]" aria-hidden="true" />
    </template>

    <template #orb>
      <ScanOrb @scan="startScan" />
    </template>

    <template #hint>
      <p data-part="scan-hint">{{ firstRun ? t('smartScan.firstRunHint') : t('smartScan.scanHint') }}</p>
      <RouterLink
        v-if="hasLastResults"
        to="/results"
        data-action="last-results"
        class="font-medium text-accent hover:underline"
      >
        {{ t('smartScan.seeLastResults') }}
      </RouterLink>
    </template>

    <CategoryList :title="t('smartScan.looksAt')" :rows="rows" />
  </ScanColumn>
</template>
