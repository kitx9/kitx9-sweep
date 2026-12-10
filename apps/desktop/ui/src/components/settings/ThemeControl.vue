<script setup lang="ts">
import { computed } from 'vue';
import { useTheme, type ThemePreference } from '../../composables/useTheme';
import { t } from '../../i18n';
import SegmentedControl from '../ui/SegmentedControl.vue';
import type { SegmentedOption } from '../ui/types';

const { preference, setTheme } = useTheme();

const options = computed<SegmentedOption<ThemePreference>[]>(() => [
  { value: 'system', label: t('theme.system') },
  { value: 'light', label: t('theme.light') },
  { value: 'dark', label: t('theme.dark') },
]);
</script>

<template>
  <SegmentedControl
    :options="options"
    :model-value="preference"
    :label="t('theme.label')"
    @update:model-value="setTheme"
  />
</template>
