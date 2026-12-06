<script setup lang="ts">
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { computed, onMounted, onUnmounted, watch } from 'vue';
import { RouterView, useRoute, useRouter } from 'vue-router';
import AppHeader from './components/shell/AppHeader.vue';
import AppSidebar from './components/shell/AppSidebar.vue';
import { useHealth } from './composables/useHealth';
import { usePendingApprovals } from './composables/usePendingApprovals';
import { initHomeDir } from './format';
import { initLanguage, languageEpoch, t } from './i18n';

interface TrayNavigatePayload {
  route: string;
  hash?: string;
}

const router = useRouter();
const route = useRoute();
const { count: pendingCount, refresh: refreshPending } = usePendingApprovals();
const { permission, refresh: refreshHealth } = useHealth();

const title = computed(() => (route.meta.titleKey ? t(route.meta.titleKey) : t('app.title')));

// The badge follows the plans: re-read them after every navigation (approving
// or creating a plan ends with one) and when the window comes back to front.
watch(
  () => route.fullPath,
  () => void refreshPending(),
);
watch(languageEpoch, () => void refreshHealth());
function onFocus(): void {
  void refreshPending();
}

let unlistenTray: UnlistenFn | null = null;
let disposed = false;

onMounted(async () => {
  void initLanguage();
  void initHomeDir();
  void refreshPending();
  void refreshHealth();
  window.addEventListener('focus', onFocus);
  try {
    const stop = await listen<TrayNavigatePayload>('tray:navigate', (event) => {
      if (event.payload.route === '/approve') {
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
  window.removeEventListener('focus', onFocus);
  unlistenTray?.();
  unlistenTray = null;
});
</script>

<template>
  <!-- The window background stays transparent where the OS draws a material
       (the sidebar); the content column is always opaque. -->
  <div class="flex h-screen text-text">
    <AppSidebar :pending-count="pendingCount" :permission="permission" />
    <div class="flex min-w-0 flex-1 flex-col bg-bg">
      <AppHeader :title="title" />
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
  </div>
</template>
