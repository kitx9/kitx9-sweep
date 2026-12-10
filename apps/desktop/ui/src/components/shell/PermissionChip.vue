<script setup lang="ts">
import type { PermissionHealth } from '../../composables/useHealth';
import { t } from '../../i18n';

defineProps<{
  status: PermissionHealth;
}>();

defineEmits<{ open: [] }>();
</script>

<template>
  <!-- Shown only while access is off; granted or not yet checked says nothing.
       A click opens the Full Disk Access sheet again. -->
  <Transition name="kx-chip">
    <button
      v-if="status === 'missing'"
      type="button"
      class="flex w-full min-w-0 cursor-default items-center gap-[7px] rounded-[7px] bg-pending-soft px-2 py-[7px] text-left text-caption text-text transition-[filter] duration-150 ease-native hover:brightness-[0.97] focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-focus dark:hover:brightness-110"
      data-part="permission-chip"
      @click="$emit('open')"
    >
      <span class="size-2 shrink-0 rounded-full bg-pending-solid" aria-hidden="true" />
      <span class="min-w-0 truncate">{{ t('app.fdaOff') }}</span>
    </button>
  </Transition>
</template>

<style scoped>
/* Rises in when the doctor reports access off, fades out once it is on.
   Reduced motion leaves only the fade (style.css). */
.kx-chip-enter-active {
  transition:
    opacity var(--kx-duration-spring) var(--kx-spring),
    transform var(--kx-duration-spring) var(--kx-spring);
}
.kx-chip-leave-active {
  transition: opacity var(--kx-duration-sheet-leave) var(--kx-ease-in);
}
.kx-chip-enter-from {
  opacity: 0;
  transform: translateY(4px);
}
.kx-chip-leave-to {
  opacity: 0;
}
</style>
