<script setup lang="ts">
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { computed, onMounted, onUnmounted, watch } from 'vue';
import { RouterView, useRoute, useRouter } from 'vue-router';
import UndoBanner from './components/cleaned/UndoBanner.vue';
import FullDiskAccessSheet from './components/onboarding/FullDiskAccessSheet.vue';
import AppHeader from './components/shell/AppHeader.vue';
import AppSidebar from './components/shell/AppSidebar.vue';
import { useFullDiskAccessPrompt } from './composables/useFullDiskAccessPrompt';
import { useHealth } from './composables/useHealth';
import { initHomeDir } from './format';
import { initLanguage, languageEpoch, t } from './i18n';

interface TrayNavigatePayload {
  route: string;
  hash?: string;
}

const router = useRouter();
const route = useRoute();
const { permission, refresh: refreshHealth } = useHealth();
const { visible: fdaVisible, start: startFda, dismiss: dismissFda, finish: finishFda } =
  useFullDiskAccessPrompt();

/** Access was granted: close the sheet and let the dot catch up. */
function onFdaDone(): void {
  finishFda();
  void refreshHealth();
}

const title = computed(() => (route.meta.titleKey ? t(route.meta.titleKey) : t('app.title')));

// The doctor reports in the configured language: read it again after a switch.
watch(languageEpoch, () => void refreshHealth());

let unlistenTray: UnlistenFn | null = null;
let disposed = false;

onMounted(async () => {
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
  disposed = true;
  unlistenTray?.();
  unlistenTray = null;
});
</script>

<template>
  <!-- The window background stays transparent where the OS draws a material
       (the sidebar); the content column is always opaque. -->
  <div class="flex h-screen text-text">
    <AppSidebar :permission="permission" />
    <div class="flex min-w-0 flex-1 flex-col bg-bg">
      <AppHeader :title="title" />
      <!-- The last clean can be undone from any page but Cleaned, which has its own Undo. -->
      <UndoBanner v-if="route.name !== 'cleaned'" />
      <main class="min-h-0 min-w-0 flex-1 overflow-hidden">
        <!-- A language switch remounts the page, so it reads its data again in
             the new language. The old page leaves at once and the new one fades in. -->
        <RouterView v-slot="{ Component, route: current }">
          <Transition name="kx-page" mode="out-in">
            <component :is="Component" :key="`${String(current.name)}:${languageEpoch}`" />
          </Transition>
        </RouterView>
      </main>
    </div>
    <FullDiskAccessSheet
      v-if="fdaVisible"
      @dismiss="dismissFda"
      @done="onFdaDone"
    />
  </div>
</template>
