<script setup lang="ts">
import { toolbarActions } from '../../composables/useToolbar';
</script>

<template>
  <!-- A screen's toolbar buttons: teleported into the window toolbar, or
       inline when the screen is mounted on its own (tests). -->
  <Teleport v-if="toolbarActions" :to="toolbarActions">
    <slot />
  </Teleport>
  <div v-else class="flex shrink-0 items-center gap-2" data-part="inline-actions">
    <slot />
  </div>
</template>
