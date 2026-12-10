<script setup lang="ts">
// What Undo or Empty Trash did, floating over the bottom of the list for a few
// seconds. The live region stays in the page so a new message is read out.
import { onBeforeUnmount, watch } from 'vue';
import { t } from '../../i18n';
import { Icon } from '../icons';

const props = defineProps<{ lines: string[] | null }>();
const emit = defineEmits<{ dismiss: [] }>();

/** Long enough to read one line; each further line adds time. */
const BASE_MS = 4000;
const LINE_MS = 2000;

let timer: ReturnType<typeof setTimeout> | undefined;

watch(
  () => props.lines,
  (lines) => {
    clearTimeout(timer);
    if (lines) {
      timer = setTimeout(() => emit('dismiss'), BASE_MS + (lines.length - 1) * LINE_MS);
    }
  },
  { immediate: true },
);

onBeforeUnmount(() => clearTimeout(timer));
</script>

<template>
  <div
    role="status"
    aria-live="polite"
    class="pointer-events-none absolute inset-x-0 bottom-[70px] z-20 flex justify-center px-page"
  >
    <Transition name="history-toast">
      <div
        v-if="lines"
        class="pointer-events-auto flex max-w-lg items-center gap-2.5 rounded-[18px] bg-toast py-[5px] pr-2 pl-3.5 text-body text-toast-fg shadow-overlay"
        data-part="toast"
      >
        <Icon name="check" :size="14" class="shrink-0 text-toast-ok" />
        <div class="min-w-0 py-0.5">
          <p v-for="line in lines" :key="line">{{ line }}</p>
        </div>
        <button
          type="button"
          class="shrink-0 rounded-full p-1 opacity-70 hover:bg-toast-hover hover:opacity-100"
          :aria-label="t('history.undo.dismiss')"
          data-action="dismiss-toast"
          @click="emit('dismiss')"
        >
          <Icon name="close" :size="12" />
        </button>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.history-toast-enter-active,
.history-toast-leave-active {
  transition:
    transform var(--kx-duration-spring) var(--kx-spring),
    opacity var(--kx-duration-snap) var(--kx-ease);
}
.history-toast-enter-from,
.history-toast-leave-to {
  transform: translateY(16px);
  opacity: 0;
}
</style>
