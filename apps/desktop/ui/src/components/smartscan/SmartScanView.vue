<script setup lang="ts">
import { FileText, Hammer, HardDrive, Package } from 'lucide-vue-next';
import { computed, onMounted, onUnmounted, ref } from 'vue';
import { RouterLink, useRouter } from 'vue-router';
import { diskSpace, type DiskSpace } from '../../api/consumer';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { t } from '../../i18n';

const router = useRouter();
const flow = useCleanFlow();

const disk = ref<DiskSpace | null>(null);
let disposed = false;

/** Decimal byte formatting (base 1000), matching system file managers. */
function formatDecimalBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return '0 B';
  }
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  if (bytes < 1000) {
    return `${Math.round(bytes)} B`;
  }
  let value = bytes;
  let idx = 0;
  while (value >= 1000 && idx < units.length - 1) {
    value /= 1000;
    idx += 1;
  }
  if (value >= 999.5 && idx < units.length - 1) {
    value /= 1000;
    idx += 1;
  }
  const formatted = value >= 100 ? String(Math.round(value)) : value.toFixed(1).replace(/\.0$/, '');
  return `${formatted} ${units[idx]}`;
}

const diskLabel = computed(() => {
  if (!disk.value || disk.value.total_bytes <= 0) {
    return null;
  }
  const free = formatDecimalBytes(disk.value.free_bytes);
  const total = formatDecimalBytes(disk.value.total_bytes);
  const mount = disk.value.mount.trim();
  if (mount && mount !== '/') {
    return t('smartScan.diskSpaceWithMount', { mount, free, total });
  }
  return t('smartScan.diskSpace', { free, total });
});

const hasLastResults = computed(() => flow.state.phase === 'results');

const highlights = [
  { key: 'caches', icon: Package, labelKey: 'smartScan.highlights.caches' },
  { key: 'builds', icon: Hammer, labelKey: 'smartScan.highlights.builds' },
  { key: 'logs', icon: FileText, labelKey: 'smartScan.highlights.logs' },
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

function startScan(): void {
  flow.reset();
  flow.setPhase('scanning');
  void router.push('/scanning');
}

onMounted(() => {
  void loadDiskSpace();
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
    <div class="flex min-h-5 items-center justify-end">
      <div
        v-if="diskLabel"
        class="inline-flex items-center gap-1.5 text-caption text-muted tabular-nums"
        data-part="disk-space"
      >
        <HardDrive class="size-3.5 shrink-0 text-subtle" :stroke-width="1.75" aria-hidden="true" />
        <span>{{ diskLabel }}</span>
      </div>
    </div>

    <div class="flex flex-1 flex-wrap items-center justify-center gap-10 py-6 lg:gap-14">
      <svg
        class="h-auto w-56 shrink-0"
        viewBox="0 0 240 200"
        role="img"
        :aria-label="t('smartScan.illustrationLabel')"
        data-part="illustration"
      >
        <rect
          x="44"
          y="82"
          width="152"
          height="44"
          rx="12"
          fill="var(--kx-surface)"
          stroke="var(--kx-line-strong)"
          stroke-width="1.75"
        />
        <line
          x1="62"
          y1="104"
          x2="132"
          y2="104"
          stroke="var(--kx-line-strong)"
          stroke-width="1.75"
          stroke-linecap="round"
        />
        <circle
          cx="172"
          cy="104"
          r="4"
          fill="var(--kx-surface-2)"
          stroke="var(--kx-muted)"
          stroke-width="1.75"
        />

        <rect
          x="44"
          y="132"
          width="152"
          height="48"
          rx="12"
          fill="var(--kx-surface-2)"
          stroke="var(--kx-line-strong)"
          stroke-width="1.75"
        />
        <line
          x1="62"
          y1="156"
          x2="112"
          y2="156"
          stroke="var(--kx-accent)"
          stroke-width="1.75"
          stroke-linecap="round"
        />
        <line
          x1="120"
          y1="156"
          x2="144"
          y2="156"
          stroke="var(--kx-line-strong)"
          stroke-width="1.75"
          stroke-linecap="round"
        />
        <circle
          cx="172"
          cy="156"
          r="4"
          fill="var(--kx-ok-soft)"
          stroke="var(--kx-ok)"
          stroke-width="1.75"
        />

        <path
          d="M52 62 C 94 26, 152 24, 192 52"
          fill="none"
          stroke="var(--kx-accent)"
          stroke-width="1.75"
          stroke-linecap="round"
          stroke-dasharray="2 7"
        />
        <path
          d="M202 28 L204.6 37.4 L214 40 L204.6 42.6 L202 52 L199.4 42.6 L190 40 L199.4 37.4 Z"
          fill="var(--kx-accent-soft)"
          stroke="var(--kx-accent)"
          stroke-width="1.5"
          stroke-linejoin="round"
        />
        <path
          d="M28 80 L29.8 86.2 L36 88 L29.8 89.8 L28 96 L26.2 89.8 L20 88 L26.2 86.2 Z"
          fill="var(--kx-accent-soft)"
          stroke="var(--kx-accent)"
          stroke-width="1.5"
          stroke-linejoin="round"
        />
        <circle cx="76" cy="46" r="2.25" fill="var(--kx-accent)" />
        <circle cx="144" cy="30" r="1.75" fill="var(--kx-muted)" />
      </svg>

      <div class="flex max-w-sm flex-1 basis-72 flex-col gap-4">
        <h1 class="text-[32px] leading-tight font-semibold tracking-tight text-text">
          {{ t('smartScan.title') }}
        </h1>
        <p class="text-base leading-relaxed text-muted">
          {{ t('smartScan.subtitle') }}
        </p>
        <ul class="mt-1 flex flex-col gap-3" data-part="highlights">
          <li
            v-for="item in highlights"
            :key="item.key"
            class="flex items-center gap-3 text-body text-text"
            :data-highlight="item.key"
          >
            <span
              class="flex size-7 shrink-0 items-center justify-center rounded-md border border-line bg-surface text-muted"
              aria-hidden="true"
            >
              <component :is="item.icon" class="size-4" :stroke-width="1.6" />
            </span>
            <span>{{ t(item.labelKey) }}</span>
          </li>
        </ul>
      </div>
    </div>

    <div class="flex flex-col items-center gap-3 pb-2">
      <button
        type="button"
        data-action="scan"
        class="flex size-[100px] items-center justify-center rounded-full bg-accent text-[17px] font-semibold text-accent-fg transition-[background-color,transform] duration-150 ease-native select-none hover:scale-[1.03] hover:bg-accent-hover active:scale-[0.97] motion-reduce:hover:scale-100 motion-reduce:active:scale-100"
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
</template>
