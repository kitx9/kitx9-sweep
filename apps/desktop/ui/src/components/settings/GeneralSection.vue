<script setup lang="ts">
import { t } from '../../i18n';
import Card from '../ui/Card.vue';
import LanguageSwitch from './LanguageSwitch.vue';
import ThemeControl from './ThemeControl.vue';
</script>

<template>
  <!-- Appearance and Language, moved here from the window chrome. -->
  <Card :title="t('settings.general.title')" flush data-section="general">
    <ul class="divide-y divide-line">
      <li class="flex min-h-[38px] items-center justify-between gap-3 px-card py-1.5" data-row="appearance">
        <span class="min-w-0 text-body text-text">{{ t('settings.appearance') }}</span>
        <ThemeControl />
      </li>
      <li class="flex min-h-[38px] items-center justify-between gap-3 px-card py-1.5" data-row="language">
        <span class="min-w-0 text-body text-text">{{ t('language.label') }}</span>
        <LanguageSwitch />
      </li>
    </ul>
  </Card>
</template>
