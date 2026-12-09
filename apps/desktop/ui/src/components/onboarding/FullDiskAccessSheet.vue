<script setup lang="ts">
import { ArrowUpRight, LoaderCircle, LockKeyhole, ShieldCheck } from 'lucide-vue-next';
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { getFullDiskAccess, openFullDiskAccessSettings } from '../../api/system';
import { t } from '../../i18n';
import Button from '../ui/Button.vue';
import Sheet from '../ui/Sheet.vue';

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
    @close="emit('dismiss')"
  >
    <div :data-stage="stage" data-testid="fda-sheet">
      <template v-if="stage === 'needed'">
        <LockKeyhole class="mb-2 size-5 text-accent" :stroke-width="1.5" aria-hidden="true" />
        <p>{{ t('fda.body') }}</p>
        <ol class="mt-3 list-decimal space-y-1 pl-5 text-caption text-muted">
          <li>{{ t('fda.step1') }}</li>
          <li>{{ t('fda.step2') }}</li>
          <li>{{ t('fda.step3') }}</li>
        </ol>
      </template>
      <template v-else-if="stage === 'waiting'">
        <p class="flex items-center gap-2 font-medium" role="status">
          <LoaderCircle class="size-4 shrink-0 animate-spin text-accent" aria-hidden="true" />
          {{ t('fda.waiting') }}
        </p>
        <p class="mt-2 text-caption text-muted">{{ t('fda.waitingBody') }}</p>
      </template>
      <template v-else>
        <ShieldCheck class="mb-2 size-5 text-ok" :stroke-width="1.5" aria-hidden="true" />
        <p role="status">{{ t('fda.grantedBody') }}</p>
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
      <Button data-action="not-now" @click="emit('dismiss')">{{ t('fda.notNow') }}</Button>
      <Button
        data-action="open"
        :variant="stage === 'needed' ? 'primary' : 'secondary'"
        @click="openSettings"
      >
        {{ stage === 'needed' ? t('fda.open') : t('fda.openAgain') }}
        <ArrowUpRight class="size-4" aria-hidden="true" />
      </Button>
    </template>
  </Sheet>
</template>
