<script setup lang="ts">
import { Check, Copy } from 'lucide-vue-next';
import { onUnmounted, ref } from 'vue';
import { t } from '../../i18n';

const props = defineProps<{ label: string; value: string }>();

const copied = ref(false);
let timer: ReturnType<typeof setTimeout> | null = null;

async function copy() {
  try {
    await navigator.clipboard.writeText(props.value);
    copied.value = true;
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => (copied.value = false), 1500);
  } catch {
    copied.value = false;
  }
}
onUnmounted(() => timer && clearTimeout(timer));
</script>

<template>
  <div class="flex items-center justify-between gap-3 py-2.5">
    <div class="min-w-0">
      <div class="text-xs text-muted">{{ label }}</div>
      <div class="mt-0.5 break-all font-mono text-xs text-text">{{ value }}</div>
    </div>
    <button
      type="button"
      class="inline-flex shrink-0 items-center gap-1.5 rounded-control border border-line px-2 py-1 text-xs text-muted hover:bg-surface-2 hover:text-text"
      :aria-label="`${t('doctor.copy')}: ${label}`"
      @click="copy"
    >
      <component :is="copied ? Check : Copy" class="h-3.5 w-3.5" aria-hidden="true" />
      {{ copied ? t('doctor.copied') : t('doctor.copy') }}
    </button>
  </div>
</template>
