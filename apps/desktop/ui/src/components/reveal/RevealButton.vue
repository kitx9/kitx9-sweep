<script setup lang="ts">
import { FolderOpen } from 'lucide-vue-next';
import { computed, ref, watch } from 'vue';
import { pathExists, revealPath } from '../../api/reveal';
import { useWindowLook } from '../../composables/useWindowLook';
import { t } from '../../i18n';
import Button from '../ui/Button.vue';
import { revealAriaKey, revealLabelKey } from './revealLabel';

const props = withDefaults(
  defineProps<{
    /** The full path to show, exactly as the engine reported it; `null` when there is none (it is gone). */
    path: string | null;
    /** The run the path is recorded in; omit for an item of the latest scan. */
    runId?: string;
    /** `text` is the labelled button; `icon` is the compact one for list rows. */
    variant?: 'text' | 'icon';
    /** What the item is called; read out by the icon button. */
    title?: string;
    /** Shown when the path is gone; defaults to the folder wording. */
    goneKey?: string;
  }>(),
  { variant: 'text', goneKey: 'details.revealGone' },
);

const { look } = useWindowLook();
const label = computed(() => t(revealLabelKey(look.value.os)));
const ariaLabel = computed(() =>
  props.variant === 'icon' && props.title
    ? t(revealAriaKey(look.value.os), { title: props.title })
    : label.value,
);

/** `false` once the path is known to be gone. An unanswered check leaves the button on. */
const present = ref(true);
let token = 0;

async function check(): Promise<void> {
  const mine = ++token;
  if (props.path === null) {
    present.value = false;
    return;
  }
  try {
    const found = await pathExists(props.path, props.runId);
    if (mine === token) present.value = found;
  } catch {
    if (mine === token) present.value = true;
  }
}

watch(() => [props.path, props.runId], check, { immediate: true });

async function reveal(): Promise<void> {
  if (props.path === null) return;
  try {
    await revealPath(props.path, props.runId);
  } catch {
    // Most likely the path vanished since the pane opened.
    void check();
  }
}
</script>

<template>
  <span
    class="inline-flex self-start"
    :title="present ? (variant === 'icon' ? label : undefined) : t(goneKey)"
    data-part="reveal"
  >
    <Button
      v-if="variant === 'text'"
      size="sm"
      :disabled="!present"
      data-action="reveal"
      @click="reveal"
    >
      <FolderOpen class="size-3.5" :stroke-width="1.75" aria-hidden="true" />
      {{ label }}
    </Button>
    <Button
      v-else
      size="sm"
      variant="ghost"
      :disabled="!present"
      :aria-label="ariaLabel"
      data-action="reveal"
      @click="reveal"
    >
      <FolderOpen class="size-3.5" :stroke-width="1.75" aria-hidden="true" />
    </Button>
  </span>
</template>
