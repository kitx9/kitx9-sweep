<script setup lang="ts">
import { Icon } from '../icons';
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { getFullDiskAccess, openFullDiskAccessSettings } from '../../api/system';
import { t } from '../../i18n';
import Button from '../ui/Button.vue';
import Sheet from '../ui/Sheet.vue';
import SuccessMark from '../ui/SuccessMark.vue';
import AccessIllustration from './AccessIllustration.vue';

/** `needed`: asking. `waiting`: System Settings was opened. `granted`: it worked. */
type Stage = 'needed' | 'waiting' | 'granted';

const emit = defineEmits<{
  /** "Not now": the caller remembers it and does not ask again. */
  dismiss: [];
  /** Access was granted and the confirmation has been shown. */
  done: [];
}>();

/** How long "granted" stays before the sheet closes itself. */
const GRANTED_MS = 1200;
/** How often to re-check while waiting and the window has focus. */
const POLL_MS = 2000;
/** The guide, in order. */
const STEPS = ['fda.step1', 'fda.step2', 'fda.step3'] as const;

const stage = ref<Stage>('needed');
const openFailed = ref(false);

let timer: ReturnType<typeof setInterval> | null = null;
let closer: ReturnType<typeof setTimeout> | null = null;
let checking = false;

async function recheck(): Promise<void> {
  if (stage.value === 'granted' || checking) {
    return;
  }
  checking = true;
  try {
    if ((await getFullDiskAccess()) === 'granted') {
      stage.value = 'granted';
      stopPolling();
      closer = setTimeout(() => emit('done'), GRANTED_MS);
    }
  } catch {
    // Keep asking: the next focus or tick tries again.
  } finally {
    checking = false;
  }
}

function onTick(): void {
  if (document.hasFocus()) {
    void recheck();
  }
}

function stopPolling(): void {
  if (timer !== null) {
    clearInterval(timer);
    timer = null;
  }
}

async function openSettings(): Promise<void> {
  openFailed.value = false;
  try {
    await openFullDiskAccessSettings();
  } catch {
    openFailed.value = true;
    return;
  }
  stage.value = 'waiting';
  timer ??= setInterval(onTick, POLL_MS);
}

onMounted(() => window.addEventListener('focus', recheck));
onBeforeUnmount(() => {
  window.removeEventListener('focus', recheck);
  stopPolling();
  if (closer !== null) {
    clearTimeout(closer);
  }
});
</script>

<template>
  <Sheet
    :title="stage === 'granted' ? t('fda.granted') : t('fda.title')"
    :dismissible="stage !== 'granted'"
    :centered="stage === 'granted'"
    @close="emit('dismiss')"
  >
    <template #art>
      <SuccessMark v-if="stage === 'granted'" class="mx-auto mt-1" data-part="fda-granted-mark" />
      <AccessIllustration v-else :waiting="stage === 'waiting'" />
    </template>
    <div :data-stage="stage" data-testid="fda-sheet">
      <p v-if="stage === 'granted'" class="kx-rise pb-1 text-muted" role="status">
        {{ t('fda.grantedBody') }}
      </p>
      <template v-else>
        <p class="text-muted">{{ t('fda.body') }}</p>
        <ol
          v-if="stage === 'needed'"
          class="kx-rise mt-3 divide-y divide-line rounded-card border border-line bg-surface-2"
        >
          <li v-for="(step, i) in STEPS" :key="step" class="flex items-start gap-2.5 px-3 py-2">
            <span
              class="flex size-[18px] shrink-0 items-center justify-center rounded-full bg-accent text-caption font-semibold text-accent-fg"
              aria-hidden="true"
              >{{ i + 1 }}</span
            >
            <span class="min-w-0">{{ t(step) }}</span>
          </li>
        </ol>
        <div
          v-else
          class="kx-rise mt-3 flex items-start gap-3 rounded-card border border-line bg-surface-2 px-3 py-2.5"
        >
          <span class="kx-fda-pulse mt-[5px]" aria-hidden="true" />
          <div class="min-w-0">
            <p class="font-medium" role="status">{{ t('fda.waiting') }}</p>
            <p class="mt-0.5 text-muted">{{ t('fda.waitingBody') }}</p>
          </div>
        </div>
      </template>
      <p
        v-if="openFailed"
        role="alert"
        class="mt-3 rounded-control bg-danger-soft px-3 py-2 text-danger"
        data-testid="fda-open-failed"
      >
        {{ t('fda.openFailed') }}
      </p>
    </div>
    <template v-if="stage !== 'granted'" #actions>
      <Button class="mr-auto" data-action="not-now" @click="emit('dismiss')">{{ t('fda.notNow') }}</Button>
      <!-- The default button: Return opens System Settings, it never dismisses. -->
      <Button
        data-action="open"
        data-autofocus
        :variant="stage === 'needed' ? 'primary' : 'secondary'"
        @click="openSettings"
      >
        {{ stage === 'needed' ? t('fda.open') : t('fda.openAgain') }}
        <Icon name="arrow-up-right" />
      </Button>
    </template>
  </Sheet>
</template>

<style scoped>
/* The waiting dot: a soft ring leaves it every two seconds. */
.kx-fda-pulse {
  position: relative;
  flex: none;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--kx-accent-strong);
}
.kx-fda-pulse::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: 50%;
  background: var(--kx-accent-strong);
  opacity: 0;
  animation: kx-fda-pulse 2s var(--kx-ease-out) infinite;
}

@keyframes kx-fda-pulse {
  0% {
    opacity: 0.45;
    transform: scale(1);
  }
  70%,
  100% {
    opacity: 0;
    transform: scale(2.6);
  }
}

/* No growing ring under reduced motion: the dot alone breathes slowly, so it
   still says "waiting". The global rule cuts animations short, so this one
   opts out. */
@media (prefers-reduced-motion: reduce) {
  .kx-fda-pulse::after {
    animation: none !important;
  }
  .kx-fda-pulse {
    animation: kx-fda-breathe 2s ease-in-out infinite !important;
  }
}

@keyframes kx-fda-breathe {
  50% {
    opacity: 0.4;
  }
}
</style>
