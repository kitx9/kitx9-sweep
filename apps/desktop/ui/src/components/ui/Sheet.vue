<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, useId } from 'vue';

const props = withDefaults(
  defineProps<{
    title: string;
    /** Escape and a click outside close the sheet; turn off while an action runs. */
    dismissible?: boolean;
    /** Centres the title and body, for a short result such as "it worked". */
    centered?: boolean;
  }>(),
  { dismissible: true, centered: false },
);

const emit = defineEmits<{ close: [] }>();

const titleId = useId();
const overlay = ref<HTMLElement | null>(null);
const panel = ref<HTMLElement | null>(null);
let opener: HTMLElement | null = null;

const FOCUSABLE =
  'button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])';

function focusables(): HTMLElement[] {
  return panel.value ? Array.from(panel.value.querySelectorAll<HTMLElement>(FOCUSABLE)) : [];
}

function close(): void {
  if (props.dismissible) {
    emit('close');
  }
}

// Escape closes this sheet only: it is caught before anything behind it
// (such as the inspector) hears it.
function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape') {
    event.stopPropagation();
    close();
    return;
  }
  if (event.key !== 'Tab') {
    return;
  }
  // Keep Tab inside the sheet.
  const items = focusables();
  if (items.length === 0) {
    event.preventDefault();
    return;
  }
  const first = items[0]!;
  const last = items[items.length - 1]!;
  const active = document.activeElement;
  if (event.shiftKey && (active === first || !panel.value?.contains(active))) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && (active === last || !panel.value?.contains(active))) {
    event.preventDefault();
    first.focus();
  }
}

/** `--kx-duration-sheet-leave`, with a frame or two to spare. */
const LEAVE_MS = 260;

/**
 * Callers close a sheet by removing it, and a `<Transition>` that goes with its
 * component cannot animate that. So a picture of the sheet, which nothing can
 * click, focus or find as a dialog, slides away in its place.
 */
function leave(sheet: HTMLElement): void {
  const ghost = sheet.cloneNode(true) as HTMLElement;
  for (const node of ghost.querySelectorAll('[role], [aria-modal], [id]')) {
    node.removeAttribute('role');
    node.removeAttribute('aria-modal');
    node.removeAttribute('id');
  }
  ghost.setAttribute('inert', '');
  ghost.setAttribute('aria-hidden', 'true');
  ghost.dataset.part = 'sheet-leaving';
  ghost.classList.remove('kx-sheet-enter-from', 'kx-sheet-enter-active', 'kx-sheet-enter-to');
  ghost.classList.add('kx-sheet-leave-active', 'pointer-events-none');
  document.body.appendChild(ghost);
  // Two frames: the first paints it in place, the second sends it off.
  requestAnimationFrame(() => requestAnimationFrame(() => ghost.classList.add('kx-sheet-leave-to')));
  setTimeout(() => ghost.remove(), LEAVE_MS);
}

onMounted(async () => {
  opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  window.addEventListener('keydown', onKeydown, true);
  await nextTick();
  // The default button when the sheet marks one, else a text field, else the
  // primary button (Return must never fall on the button that dismisses), else
  // the first button, else the sheet itself. A destructive sheet has no
  // primary button, so it starts on Cancel.
  const target =
    panel.value?.querySelector<HTMLElement>('[data-autofocus]:not([disabled])') ??
    panel.value?.querySelector<HTMLElement>('input:not([disabled])') ??
    panel.value?.querySelector<HTMLElement>('button[data-variant="primary"]:not([disabled])') ??
    focusables()[0] ??
    panel.value;
  target?.focus();
});

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown, true);
  if (overlay.value) leave(overlay.value);
  opener?.focus();
});
</script>

<template>
  <!-- A sheet for confirmations, over a scrim. On macOS it slides down from
       under the toolbar, which stays clear; elsewhere it is a centred dialog. -->
  <Transition appear name="kx-sheet">
    <div
      ref="overlay"
      class="fixed inset-0 z-50 flex items-center justify-center overflow-hidden bg-scrim p-4 mac:top-toolbar mac:items-start mac:pt-2.5"
      data-part="sheet-scrim"
      @mousedown.self="close"
    >
      <div
        ref="panel"
        role="dialog"
        aria-modal="true"
        :aria-labelledby="titleId"
        tabindex="-1"
        class="kx-sheet-panel w-full max-w-[440px] rounded-card border border-line bg-sheet p-5 shadow-overlay outline-none"
        :class="{ 'text-center': centered }"
      >
        <!-- An optional picture above the title. -->
        <div v-if="$slots.art" class="mb-3.5">
          <slot name="art" />
        </div>
        <h2 :id="titleId" class="text-section font-semibold text-text">{{ title }}</h2>
        <div class="mt-2 text-body text-text">
          <slot />
        </div>
        <div v-if="$slots.actions" class="mt-5 flex justify-end gap-2">
          <slot name="actions" />
        </div>
      </div>
    </div>
  </Transition>
</template>
