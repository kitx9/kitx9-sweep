<script setup lang="ts">
import { Monitor, Moon, Sun } from 'lucide-vue-next';
import { computed } from 'vue';
import { useTheme, type ThemePreference } from '../../composables/useTheme';
import { t } from '../../i18n';
import SegmentedControl from '../ui/SegmentedControl.vue';
import type { SegmentedOption } from '../ui/types';

const { preference, setTheme } = useTheme();

const options = computed<SegmentedOption<ThemePreference>[]>(() => [
  { value: 'system', label: t('theme.system'), icon: Monitor },
  { value: 'light', label: t('theme.light'), icon: Sun },
  { value: 'dark', label: t('theme.dark'), icon: Moon },
]);
</script>

<template>
  <SegmentedControl
    :options="options"
    :model-value="preference"
    :label="t('theme.label')"
    icon-only
    @update:model-value="setTheme"
  />
</template>
