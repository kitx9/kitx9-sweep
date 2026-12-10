<script setup lang="ts">
// Shown on any screen but Cleaned right after a clean: it offers Undo for a few
// seconds, then leaves. History keeps Undo until the Trash is emptied.
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import { formatApiError } from '../../api/errors';
import { undoRun } from '../../api/runs';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { formatSize } from '../../format';
import { t, tp } from '../../i18n';
import { Icon } from '../icons';

/** How long the offer stays, and how long the "Restored" line stays after it. */
const OFFER_MS = 8000;
const RESULT_MS = 3200;

const flow = useCleanFlow();
const offer = computed(() => flow.state.undoOffer);
/** The result of an Undo: from here, or from the Cleaned screen that sent the user back. */
const report = computed(() => flow.state.undoNotice);

const undoing = ref(false);
const failure = ref<string | null>(null);
// The toast waits while the pointer or the keyboard is on it.
const hovered = ref(false);
const focused = ref(false);

/** Something did not come back: the user has to see it and close it. */
const incomplete = computed(
  () =>
    report.value !== null &&
    report.value.failed_count +
      report.value.skipped_count +
      report.value.gone_count +
      report.value.not_undoable_count >
      0,
);

let timer: ReturnType<typeof setTimeout> | undefined;

watch(
  () => offer.value?.run_id,
  () => {
    failure.value = null;
    hovered.value = false;
    focused.value = false;
  },
);

watch(
  [() => offer.value?.run_id, hovered, focused, undoing, failure, report],
  () => {
    clearTimeout(timer);
    const waiting = hovered.value || focused.value || undoing.value || failure.value !== null;
    if ((!offer.value && !report.value) || waiting || incomplete.value) {
      return;
    }
    timer = setTimeout(() => flow.closeUndoOffer(), report.value ? RESULT_MS : OFFER_MS);
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  clearTimeout(timer);
  // The result was shown; coming back must not offer the same Undo again.
  if (report.value) {
    flow.closeUndoOffer();
  }
});

async function onUndo(): Promise<void> {
  const current = offer.value;
  if (!current || undoing.value) return;
  undoing.value = true;
  failure.value = null;
  try {
    const done = await undoRun(current.run_id);
    // The Cleaned screen of the same clean shows the result too.
    if (flow.state.result?.run_id === current.run_id) {
      flow.setUndoReport(done);
    }
    flow.showUndoNotice(done);
    // The Undo button is gone, and took the focus with it.
    focused.value = false;
  } catch (err) {
    failure.value = formatApiError(err, t('error.unknown'));
  } finally {
    undoing.value = false;
  }
}

function onFocusOut(event: FocusEvent): void {
  const next = event.relatedTarget as Node | null;
  if (!next || !(event.currentTarget as HTMLElement).contains(next)) {
    focused.value = false;
  }
}
</script>

<template>
  <!-- Floats above the bottom bar of the screen under it. -->
  <div class="pointer-events-none absolute inset-x-0 bottom-[70px] z-30 flex justify-center px-page">
    <Transition appear name="kx-toast">
      <div
        v-if="offer || report"
        class="pointer-events-auto flex max-w-full items-center gap-2.5 rounded-[18px] bg-toast py-[5px] pr-2 pl-3.5 text-body text-toast-fg shadow-overlay"
        role="status"
        aria-live="polite"
        data-part="undo-toast"
        @mouseenter="hovered = true"
        @mouseleave="hovered = false"
        @focusin="focused = true"
        @focusout="onFocusOut"
      >
        <Icon
          :name="failure || incomplete ? 'warning' : 'check'"
          :size="14"
          :class="failure || incomplete ? 'text-toast-warn' : 'text-toast-ok'"
        />

        <div class="min-w-0 py-0.5">
          <template v-if="report">
            <p class="m-0" data-part="undo-toast-restored">
              {{
                report.restored_count > 0
                  ? tp('history.undo.restored', report.restored_count)
                  : t('history.undo.nothing')
              }}
            </p>
            <p v-if="report.gone_count > 0" class="m-0 text-toast-warn">
              {{ tp('history.undo.gone', report.gone_count) }}
            </p>
            <p v-if="report.not_undoable_count > 0" class="m-0 text-toast-warn">
              {{ tp('history.undo.notUndoable', report.not_undoable_count) }}
            </p>
            <p v-if="report.skipped_count > 0" class="m-0 text-toast-warn">
              {{ tp('history.undo.skipped', report.skipped_count) }}
            </p>
            <p v-if="report.failed_count > 0" class="m-0 text-toast-warn">
              {{ tp('history.undo.failed', report.failed_count) }}
            </p>
          </template>
          <p v-else-if="offer" class="m-0" data-part="undo-toast-text">
            {{ t('cleaned.toast.text', { size: formatSize(offer.moved_bytes) }) }}
          </p>
          <p v-if="failure" role="alert" class="m-0 text-toast-warn" data-part="undo-toast-error">
            {{ failure }}
          </p>
        </div>

        <button
          v-if="!report"
          type="button"
          class="shrink-0 rounded-full px-2 py-0.5 font-semibold whitespace-nowrap text-toast-action hover:bg-toast-hover disabled:opacity-60"
          :disabled="undoing"
          data-action="toast-undo"
          @click="onUndo"
        >
          {{ undoing ? t('cleaned.actions.undoing') : t('cleaned.actions.undo') }}
        </button>
        <button
          type="button"
          class="shrink-0 rounded-full p-1 opacity-70 hover:bg-toast-hover hover:opacity-100"
          :aria-label="t('cleaned.toast.dismiss')"
          data-action="toast-dismiss"
          @click="flow.closeUndoOffer()"
        >
          <Icon name="close" :size="12" />
        </button>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.kx-toast-enter-active,
.kx-toast-leave-active {
  transition:
    transform var(--kx-duration-spring) var(--kx-spring),
    opacity 200ms var(--kx-ease);
}
.kx-toast-enter-from,
.kx-toast-leave-to {
  opacity: 0;
  transform: translateY(16px);
}

@media (prefers-reduced-motion: reduce) {
  .kx-toast-enter-from,
  .kx-toast-leave-to {
    transform: none;
  }
}
</style>
