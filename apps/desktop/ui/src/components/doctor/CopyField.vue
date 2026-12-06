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
  <div class="flex items-center justify-between gap-3 px-card py-2.5">
    <div class="min-w-0">
      <div class="text-body text-text">{{ label }}</div>
      <div class="mt-0.5 break-all font-mono text-caption text-muted select-text">{{ value }}</div>
    </div>
    <button
      type="button"
      class="inline-flex h-6 shrink-0 items-center gap-1 rounded-control border border-control-line bg-control px-2 text-caption font-medium text-text shadow-control transition-colors duration-150 ease-native hover:bg-control-hover active:brightness-95"
      :aria-label="`${t('doctor.copy')}: ${label}`"
      @click="copy"
    >
      <component :is="copied ? Check : Copy" class="size-3.5" aria-hidden="true" />
      {{ copied ? t('doctor.copied') : t('doctor.copy') }}
    </button>
  </div>
</template>
