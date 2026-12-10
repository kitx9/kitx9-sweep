<script setup lang="ts">
// The one column Smart Scan and Scanning share: disk card, the orb, a line
// under it, then the list. Both screens use it so the orb never moves when a
// scan starts.
</script>

<template>
  <div class="h-full min-h-0 overflow-y-auto px-6 pt-[22px] pb-6 sm:px-10">
    <div class="mx-auto flex w-full max-w-[600px] flex-col gap-4">
      <slot name="disk" />
      <div class="flex flex-col items-center gap-2.5 pt-1.5 pb-0.5">
        <slot name="orb" />
        <div class="flex min-h-[18px] flex-wrap items-center justify-center gap-x-1.5 gap-y-1 text-center text-[12px] text-subtle">
          <slot name="hint" />
        </div>
      </div>
      <slot />
    </div>
  </div>
</template>
