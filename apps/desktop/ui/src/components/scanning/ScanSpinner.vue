<template>
  <!-- A small spinner for "being read right now". It stands still under reduced motion. -->
  <span
    class="size-3 shrink-0 animate-spin rounded-full border-[1.5px] border-line-strong border-t-accent motion-reduce:animate-none"
    aria-hidden="true"
    data-part="spinner"
  />
</template>
