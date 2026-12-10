<script setup lang="ts">
import { Icon } from './icons';
import Button from './ui/Button.vue';

defineProps<{
  kind: 'loading' | 'error' | 'empty';
  /** Error heading (error only). */
  title?: string;
  /** Loading/empty text, or the error detail. */
  message: string;
  /** Retry button label; the button shows only when set (error only). */
  retryLabel?: string;
}>();

const emit = defineEmits<{ retry: [] }>();
</script>

<template>
  <div
    v-if="kind === 'error'"
    role="alert"
    class="flex items-start gap-3 rounded-card border border-danger-line bg-danger-soft p-5"
  >
    <Icon name="alert-circle" class="mt-0.5 shrink-0 text-danger" />
    <div class="flex min-w-0 flex-col items-start gap-2">
      <div v-if="title" class="text-body font-semibold text-danger">
        {{ title }}
      </div>
      <p class="text-body text-text">{{ message }}</p>
      <Button v-if="retryLabel" size="sm" class="mt-1" @click="emit('retry')">
        {{ retryLabel }}
      </Button>
    </div>
  </div>
  <div
    v-else
    :data-state="kind"
    :role="kind === 'loading' ? 'status' : undefined"
    class="flex flex-1 flex-col items-center justify-center gap-2 rounded-card border border-dashed border-line-strong py-16 text-body text-muted"
  >
    <Icon
      v-if="kind === 'loading'"
      name="spinner"
      :size="20"
      spin
      class="text-subtle"
    />
    <Icon v-else name="inbox" :size="20" class="text-subtle" />
    {{ message }}
  </div>
</template>
