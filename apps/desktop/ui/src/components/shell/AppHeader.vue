<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { toolbarActions } from '../../composables/useToolbar';
import ThemeControl from './ThemeControl.vue';

defineProps<{
  title: string;
}>();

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
  <!-- The unified toolbar: the page title and its actions, in line with the
       traffic lights on macOS. The empty parts drag the window. -->
  <header
    data-tauri-drag-region
    class="flex h-toolbar shrink-0 items-center gap-3 border-b border-line bg-toolbar px-page select-none"
  >
    <h1
      data-tauri-drag-region
      data-testid="page-title"
      class="min-w-0 flex-1 truncate text-section font-semibold text-text"
    >
      {{ title }}
    </h1>
    <div ref="actions" class="flex shrink-0 items-center gap-2" data-part="toolbar-actions" />
    <ThemeControl />
  </header>
</template>
