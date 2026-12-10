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
/* Fades in when the doctor reports access off, fades out once it is on.
   Reduced motion shortens it to a blink (style.css). */
.kx-chip-enter-active,
.kx-chip-leave-active {
  transition:
    opacity 220ms var(--kx-ease-out),
    transform 220ms var(--kx-ease-out);
}
.kx-chip-enter-from,
.kx-chip-leave-to {
  opacity: 0;
  transform: translateY(4px);
}
</style>
