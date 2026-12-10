<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from 'vue';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { useCountUp } from '../../composables/useCountUp';
import { t, tp } from '../../i18n';
import { formatSize } from '../../format';
import Button from '../ui/Button.vue';

const { state, selectedItems, selectedBytes, clearCleanProgress } = useCleanFlow();
const emit = defineEmits<{ clean: [] }>();

/** How long the selected size takes to reach its new value after a tick. */
const TWEEN_MS = 300;
const shownBytes = useCountUp(() => selectedBytes.value, TWEEN_MS, { countDown: true });

const progress = computed(() => state.cleaning);
const disabled = computed(() => progress.value !== null || selectedItems.value.length === 0);

const foundBytes = computed(() =>
  state.items.reduce((sum, i) => (state.departed.has(i.id) ? sum : sum + i.bytes_reclaimable), 0),
);
const share = computed(() => (foundBytes.value > 0 ? Math.min(1, selectedBytes.value / foundBytes.value) : 0));

const summary = computed(() => {
  const running = progress.value;
  if (running) {
    return running.done === null
      ? t('results.cleaning')
      : t('results.bar.moving', { done: running.done, total: running.total });
  }
  return selectedItems.value.length === 0
    ? t('results.bar.none')
    : tp('results.bar.selected', selectedItems.value.length, { size: formatSize(shownBytes.value) });
});

function clean(): void {
  if (!disabled.value) emit('clean');
}

// Cmd+Backspace cleans, as it moves a file to the Trash elsewhere on the Mac.
// In a text field it stays the field's own key.
function onKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Backspace' || !(event.metaKey || event.ctrlKey)) return;
  if (event.altKey || event.shiftKey || event.repeat || event.defaultPrevented) return;
  if (document.querySelector('[aria-modal="true"]')) return;
  const target = event.target;
  if (target instanceof Element && target.matches('input:not([type="checkbox"]), textarea, [contenteditable="true"]')) {
    return;
  }
  event.preventDefault();
  clean();
}

onMounted(() => {
  clearCleanProgress();
  window.addEventListener('keydown', onKeydown);
});
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown));
</script>

<template>
  <!-- Pinned under the list: what is ticked out of what was found, and the way
       to clean it. While a clean runs it shows how far along it is. -->
  <div
    class="flex h-[54px] shrink-0 items-center gap-3.5 border-t border-line bg-bg/90 pr-3.5 pl-[18px] backdrop-blur-xl"
    data-part="clean-bar"
  >
    <div class="mr-auto flex min-w-0 flex-col" :role="progress ? 'status' : undefined">
      <p class="truncate text-body font-semibold text-text tabular-nums" data-part="summary">{{ summary }}</p>
      <p class="truncate text-caption text-subtle" data-part="note">
        {{ progress ? t('results.bar.undoNote') : t('results.bar.note') }}
      </p>
    </div>
    <div
      v-if="progress"
      role="progressbar"
      :aria-label="t('results.cleaning')"
      aria-valuemin="0"
      :aria-valuemax="progress.total"
      :aria-valuenow="progress.done ?? undefined"
      class="meter"
      data-part="progress"
    >
      <div v-if="progress.done === null" class="meter-fill meter-waiting" />
      <div v-else class="meter-fill" :style="{ width: `${(progress.done / progress.total) * 100}%` }" />
    </div>
    <div
      v-else
      role="meter"
      :aria-label="t('results.bar.meter')"
      aria-valuemin="0"
      aria-valuemax="100"
      :aria-valuenow="Math.round(share * 100)"
      :aria-valuetext="
        t('results.bar.meterValue', { selected: formatSize(selectedBytes), found: formatSize(foundBytes) })
      "
      class="meter"
      data-part="meter"
    >
      <div class="meter-fill" :style="{ width: `${share * 100}%` }" />
    </div>
    <Button
      variant="primary"
      class="min-w-[76px] !h-[30px] !px-4"
      :disabled="disabled"
      aria-keyshortcuts="Meta+Backspace Control+Backspace"
      data-action="clean"
      @click="clean"
    >
      {{ t('results.bar.clean') }}
    </Button>
  </div>
</template>

<style scoped>
.meter {
  width: 120px;
  height: 4px;
  flex-shrink: 0;
  overflow: hidden;
  border-radius: 2px;
  background: var(--kx-surface-3);
}
.meter-fill {
  height: 100%;
  border-radius: 2px;
  background: var(--kx-accent);
  transition: width var(--kx-duration-spring) var(--kx-spring);
}
/* Waiting on the clean: a short stretch runs along the track. */
.meter-waiting {
  width: 40%;
  animation: meter-run 1.1s var(--kx-ease) infinite;
}
@keyframes meter-run {
  from {
    transform: translateX(-100%);
  }
  to {
    transform: translateX(250%);
  }
}
</style>
