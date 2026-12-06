<script setup lang="ts">
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { onMounted, onUnmounted } from 'vue';
import { RouterLink, RouterView, useRouter } from 'vue-router';
import { initHomeDir } from './format';
import { initLanguage, t } from './i18n';

interface TrayNavigatePayload {
  route: string;
  hash?: string;
}

const router = useRouter();
let unlistenTray: UnlistenFn | null = null;
let disposed = false;

onMounted(async () => {
  void initLanguage();
  void initHomeDir();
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
  unlistenTray?.();
  unlistenTray = null;
});
</script>

<template>
  <div class="flex h-screen bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
    <nav
      class="flex w-48 shrink-0 flex-col gap-1 border-r border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900"
    >
      <div class="mb-3 px-2 text-sm font-semibold tracking-tight text-slate-900 dark:text-slate-100">
        {{ t('app.title') }}
      </div>
      <RouterLink
        to="/"
        class="rounded-md px-2.5 py-1.5 text-sm text-slate-700 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
        exact-active-class="bg-slate-200 font-medium text-slate-950 dark:bg-slate-800 dark:text-white"
      >
        {{ t('app.nav.scan') }}
      </RouterLink>
      <RouterLink
        to="/plan"
        class="rounded-md px-2.5 py-1.5 text-sm text-slate-700 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
        active-class="bg-slate-200 font-medium text-slate-950 dark:bg-slate-800 dark:text-white"
      >
        {{ t('app.nav.plan') }}
      </RouterLink>
      <RouterLink
        to="/approve"
        class="rounded-md px-2.5 py-1.5 text-sm text-slate-700 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
        active-class="bg-slate-200 font-medium text-slate-950 dark:bg-slate-800 dark:text-white"
      >
        {{ t('app.nav.approve') }}
      </RouterLink>
      <RouterLink
        to="/runs"
        class="rounded-md px-2.5 py-1.5 text-sm text-slate-700 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
        active-class="bg-slate-200 font-medium text-slate-950 dark:bg-slate-800 dark:text-white"
      >
        {{ t('app.nav.runs') }}
      </RouterLink>
    </nav>
    <main class="min-w-0 flex-1 overflow-hidden">
      <RouterView />
    </main>
  </div>
</template>
