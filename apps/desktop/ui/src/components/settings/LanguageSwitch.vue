<script setup lang="ts">
import type { Lang } from '../../api/types.gen';
import { currentLang, setLanguage, t } from '../../i18n';
import en from '../../i18n/en.json';
import vi from '../../i18n/vi.json';

// Each language is listed under its own name, so it can be found by someone
// who cannot read the current one: the names come from each one's catalog.
const options: { value: Lang; label: string }[] = [
  { value: 'en', label: en.language.en },
  { value: 'vi', label: vi.language.vi },
];

function choose(event: Event): void {
  void setLanguage((event.target as HTMLSelectElement).value as Lang);
}
</script>

<template>
  <select
    class="kx-select h-6 shrink-0 text-caption"
    :aria-label="t('language.label')"
    :value="currentLang"
    @change="choose"
  >
    <option v-for="option in options" :key="option.value" :value="option.value" :lang="option.value">
      {{ option.label }}
    </option>
  </select>
</template>
