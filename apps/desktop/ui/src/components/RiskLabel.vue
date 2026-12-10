<script setup lang="ts">
import { computed } from 'vue';
import type { Risk } from '../api/types.gen';
import { t } from '../i18n';
import { Icon } from './icons';
import { riskLabelFor } from './riskLabel';

const props = withDefaults(
  defineProps<{
    risk: Risk | null | undefined;
    /** `pill` in the Details pane, `inline` (no fill) on a list row. */
    variant?: 'pill' | 'inline';
    /** On a selected row, where icon and words take the row's own colour. */
    selected?: boolean;
  }>(),
  { variant: 'pill', selected: false },
);

const label = computed(() => riskLabelFor(props.risk));
</script>

<template>
  <!-- The risk colour is on the icon only; the words stay neutral. -->
  <span
    v-if="label"
    class="inline-flex shrink-0 items-center whitespace-nowrap"
    :class="
      variant === 'pill'
        ? ['gap-[5px] rounded-full px-2 py-[3px] text-caption font-medium text-text', label.softClass]
        : ['gap-[5px] text-caption', selected ? 'text-accent-fg' : 'text-muted']
    "
    :data-risk="risk"
    data-part="risk-label"
  >
    <span class="flex" :class="selected ? '' : label.iconClass" data-part="risk-icon">
      <Icon :name="label.icon" :size="12" />
    </span>
    {{ t(label.key) }}
  </span>
</template>
