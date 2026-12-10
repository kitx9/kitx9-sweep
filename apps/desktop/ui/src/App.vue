<script setup lang="ts">
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { RouterView, useRoute, useRouter } from 'vue-router';
import UndoToast from './components/cleaned/UndoToast.vue';
import FullDiskAccessSheet from './components/onboarding/FullDiskAccessSheet.vue';
import AppWindow from './components/shell/AppWindow.vue';
import { useFullDiskAccessPrompt } from './composables/useFullDiskAccessPrompt';
import { useHealth } from './composables/useHealth';
import { toolbarTextFor } from './composables/useToolbar';
import { initHomeDir } from './format';
import { initLanguage, languageEpoch, t } from './i18n';

interface TrayNavigatePayload {
  route: string;
  hash?: string;
}

const router = useRouter();
const route = useRoute();
const { permission, refresh: refreshHealth } = useHealth();
const {
  visible: fdaVisible,
  start: startFda,
  open: openFda,
  dismiss: dismissFda,
  finish: finishFda,
} = useFullDiskAccessPrompt();

/** Access was granted: close the sheet and let the dot catch up. */
function onFdaDone(): void {
  finishFda();
  void refreshHealth();
}

// The route names the screen; the screen itself may say more (useToolbarText).
const toolbarText = computed(() => toolbarTextFor(String(route.name ?? '')));
const title = computed(
  () => toolbarText.value.title ?? (route.meta.titleKey ? t(route.meta.titleKey) : t('app.title')),
);
const subtitle = computed(() => toolbarText.value.subtitle);

// Smart Scan and Scanning share one column, and the Scan button turns into the
// progress ring where it sits: the page itself does not move between the two.
const SHARED_LAYOUT = ['smart-scan', 'scanning'];
const pageTransition = ref('kx-page');
watch(
  () => route.name,
  (to, from) => {
    const shared = [to, from].every((name) => SHARED_LAYOUT.includes(String(name)));
    pageTransition.value = shared ? 'kx-steady' : 'kx-page';
  },
);

// The doctor reports in the configured language: read it again after a switch.
watch(languageEpoch, () => void refreshHealth());

/** The system shortcut for settings: Command (Control elsewhere) and comma. */
function onKeydown(event: KeyboardEvent): void {
  if (event.key !== ',' || !(event.metaKey || event.ctrlKey) || event.altKey || event.shiftKey) {
    return;
  }
  event.preventDefault();
  void router.push({ name: 'settings' });
}

let unlistenTray: UnlistenFn | null = null;
let disposed = false;

onMounted(async () => {
  window.addEventListener('keydown', onKeydown);
  void initLanguage();
  void initHomeDir();
  void refreshHealth();
  void startFda();
  try {
    // The path is the one `open_approve_page` sends from the tray.
    const stop = await listen<TrayNavigatePayload>('tray:navigate', (event) => {
      if (event.payload.route === '/advanced/approve') {
        void router.push(
          event.payload.hash
            ? { name: 'approve', query: { hash: event.payload.hash } }
            : { name: 'approve' },
        );
      }
    });
    if (disposed) {
      stop();
    } else {
      unlistenTray = stop;
    }
  } catch {
    // Ignore when running outside the Tauri runtime (e.g. plain browser dev/tests).
  }
});

onUnmounted(() => {
  window.removeEventListener('keydown', onKeydown);
  disposed = true;
  unlistenTray?.();
  unlistenTray = null;
});
</script>

<template>
  <AppWindow :title="title" :subtitle="subtitle" :permission="permission" @open-access="openFda">
    <!-- Right after a clean, a toast offers Undo on any page but Cleaned,
         which has its own. -->
    <template #banner>
      <UndoToast v-if="route.name !== 'cleaned'" />
    </template>
    <!-- A language switch remounts the page, so it reads its data again in
         the new language. The old page leaves at once and the new one fades in. -->
    <RouterView v-slot="{ Component, route: current }">
      <Transition :name="pageTransition" mode="out-in">
        <component :is="Component" :key="`${String(current.name)}:${languageEpoch}`" />
      </Transition>
    </RouterView>
    <template #overlay>
      <FullDiskAccessSheet v-if="fdaVisible" @dismiss="dismissFda" @done="onFdaDone" />
    </template>
  </AppWindow>
</template>
