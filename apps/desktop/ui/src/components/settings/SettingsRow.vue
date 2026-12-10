<script setup lang="ts">
defineProps<{ label: string }>();
</script>

<template>
  <!-- A form row: the label on the left, its control on the right, and an
       inset hairline above every row but the first. -->
  <div
    class="relative flex min-h-[38px] items-center gap-2.5 px-3 py-1 before:absolute before:top-0 before:right-0 before:left-3 before:h-[0.5px] before:bg-line first:before:hidden"
  >
    <span class="mr-auto min-w-0 text-body text-text">{{ label }}</span>
    <slot />
  </div>
</template>
