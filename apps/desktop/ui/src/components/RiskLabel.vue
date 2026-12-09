<script setup lang="ts">
import { computed } from 'vue';
import type { Risk } from '../api/types.gen';
import { t } from '../i18n';
import { riskLabelFor } from './riskLabel';
import Badge from './ui/Badge.vue';

// The root is one of two elements, so attributes are placed by hand.
defineOptions({ inheritAttrs: false });

const props = withDefaults(
  defineProps<{
    risk: Risk | null | undefined;
    /** `pill` in the Details pane, `inline` (text only) on a list row. */
    variant?: 'pill' | 'inline';
  }>(),
  { variant: 'pill' },
);

const label = computed(() => riskLabelFor(props.risk));
</script>

<template>
  <template v-if="label">
    <Badge v-if="variant === 'pill'" v-bind="$attrs" :tone="label.tone" :data-risk="risk" data-part="risk-label">
      <component :is="label.icon" class="mr-1 size-3" :stroke-width="1.75" aria-hidden="true" />
      {{ t(label.key) }}
    </Badge>
    <span
      v-else
      v-bind="$attrs"
      class="inline-flex items-center gap-1 text-caption font-medium whitespace-nowrap"
      :class="label.textClass"
      :data-risk="risk"
      data-part="risk-label"
    >
      <component :is="label.icon" class="size-3" :stroke-width="1.75" aria-hidden="true" />
      {{ t(label.key) }}
    </span>
  </template>
</template>
