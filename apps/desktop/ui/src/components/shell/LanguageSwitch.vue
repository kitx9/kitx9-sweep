<script setup lang="ts">
import { computed } from 'vue';
import type { Lang } from '../../api/types.gen';
import { currentLang, setLanguage, t } from '../../i18n';
import SegmentedControl from '../ui/SegmentedControl.vue';
import type { SegmentedOption } from '../ui/types';

const options = computed<SegmentedOption<Lang>[]>(() => [
  { value: 'en', label: t('language.code.en'), ariaLabel: t('language.en') },
  { value: 'vi', label: t('language.code.vi'), ariaLabel: t('language.vi') },
]);
</script>

<template>
  <SegmentedControl
    :options="options"
    :model-value="currentLang"
    :label="t('language.label')"
    @update:model-value="setLanguage"
  />
</template>
