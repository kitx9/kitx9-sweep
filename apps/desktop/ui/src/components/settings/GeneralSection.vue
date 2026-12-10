<script setup lang="ts">
import { t } from '../../i18n';
import FullDiskAccessRow from './FullDiskAccessRow.vue';
import LanguageSwitch from './LanguageSwitch.vue';
import SettingsGroup from './SettingsGroup.vue';
import SettingsRow from './SettingsRow.vue';
import ThemeControl from './ThemeControl.vue';
</script>

<template>
  <SettingsGroup :title="t('settings.general.title')" data-section="general">
    <SettingsRow :label="t('settings.appearance')" data-row="appearance">
      <ThemeControl />
    </SettingsRow>
    <SettingsRow :label="t('language.label')" data-row="language">
      <LanguageSwitch />
    </SettingsRow>
    <FullDiskAccessRow />
  </SettingsGroup>
</template>
