<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';
import type { PermissionHealth } from '../../composables/useHealth';
import { toolbarActions } from '../../composables/useToolbar';
import AppSidebar from './AppSidebar.vue';

defineProps<{
  /** Names the current screen in the toolbar. */
  title: string;
  /** One short status line under the title. */
  subtitle?: string;
  permission: PermissionHealth;
}>();

defineEmits<{ 'open-access': [] }>();

// Screens teleport their buttons into this box (see useToolbar).
const actions = ref<HTMLElement | null>(null);
onMounted(() => {
  toolbarActions.value = actions.value;
});
onBeforeUnmount(() => {
  if (toolbarActions.value === actions.value) {
    toolbarActions.value = null;
  }
});
</script>

<template>
  <!-- The window frame: a translucent sidebar with the window buttons, and a
       content column under one unified toolbar. The window background stays
       transparent where the OS draws a material (the sidebar); the content
       column is always opaque. -->
  <div class="flex h-screen text-text" data-part="app-window">
    <AppSidebar :permission="permission" @open-access="$emit('open-access')" />
    <div class="relative flex min-w-0 flex-1 flex-col bg-bg">
      <!-- The unified toolbar, 52 px: title and subtitle on the left, the
           screen's actions on the right. The empty parts drag the window. -->
      <header
        data-tauri-drag-region
        class="relative z-10 flex h-toolbar shrink-0 items-center gap-2 border-b border-line bg-toolbar pr-3 pl-[18px] select-none"
        data-part="toolbar"
      >
        <div data-tauri-drag-region class="mr-auto flex min-w-0 flex-col justify-center" data-part="toolbar-title">
          <slot name="title">
            <h1
              data-tauri-drag-region
              data-testid="page-title"
              class="truncate text-section font-semibold tracking-[-0.01em] text-text"
            >
              {{ title }}
            </h1>
            <p
              v-if="subtitle"
              data-tauri-drag-region
              data-testid="page-subtitle"
              class="truncate text-caption text-subtle tabular-nums"
            >
              {{ subtitle }}
            </p>
          </slot>
        </div>
        <div ref="actions" class="flex shrink-0 items-center gap-2" data-part="toolbar-actions">
          <slot name="actions" />
        </div>
      </header>
      <slot name="banner" />
      <main class="min-h-0 min-w-0 flex-1 overflow-hidden">
        <slot />
      </main>
    </div>
    <slot name="overlay" />
  </div>
</template>
