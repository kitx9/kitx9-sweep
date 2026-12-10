<script setup lang="ts">
import { onMounted } from 'vue';
import { Icon } from '../components/icons';
import DeveloperTools from '../components/settings/DeveloperTools.vue';
import ExclusionsSection from '../components/settings/ExclusionsSection.vue';
import GeneralSection from '../components/settings/GeneralSection.vue';
import ProjectFoldersSection from '../components/settings/ProjectFoldersSection.vue';
import ToolbarActions from '../components/shell/ToolbarActions.vue';
import StateBlock from '../components/StateBlock.vue';
import { useToolbarText } from '../composables/useToolbar';
import { useUserSettings } from '../composables/useUserSettings';
import { t } from '../i18n';

const userSettings = useUserSettings();
onMounted(userSettings.load);

useToolbarText(() => ({ subtitle: t('settings.toolbarSub') }));
</script>

<template>
  <div class="h-full min-h-0 overflow-y-auto px-page pt-[18px] pb-7" data-page="settings">
    <!-- The quiet tick after each save, in the toolbar so it shows wherever
         the form is scrolled to. -->
    <ToolbarActions>
      <p role="status" class="text-caption text-muted">
        <Transition name="kx-saved">
          <span v-if="userSettings.saved" class="flex items-center gap-1" data-testid="saved">
            <Icon name="check" :size="14" class="text-ok" />
            {{ t('settings.saved') }}
          </span>
        </Transition>
      </p>
    </ToolbarActions>
    <div class="mx-auto flex max-w-[560px] flex-col gap-[18px]">
      <!-- Appearance and Language are local: they show even when the settings fail to load. -->
      <GeneralSection />
      <StateBlock
        v-if="userSettings.loadError"
        kind="error"
        :title="t('settings.errorTitle')"
        :message="userSettings.loadError"
        :retry-label="t('settings.retry')"
        @retry="userSettings.load"
      />
      <template v-else-if="userSettings.settings">
        <ProjectFoldersSection :store="userSettings" />
        <ExclusionsSection :store="userSettings" />
      </template>
      <DeveloperTools />
      <p
        v-if="userSettings.saveError"
        role="alert"
        class="sticky bottom-0 rounded-control border border-danger-line bg-danger-soft px-3 py-2 text-caption text-danger"
        data-testid="save-error"
      >
        {{ userSettings.saveError }}
      </p>
    </div>
  </div>
</template>

<style scoped>
.kx-saved-enter-active,
.kx-saved-leave-active {
  transition:
    opacity var(--kx-duration-snap) var(--kx-spring-snap),
    transform var(--kx-duration-snap) var(--kx-spring-snap);
}
.kx-saved-enter-from {
  opacity: 0;
  transform: scale(0.85);
}
.kx-saved-leave-to {
  opacity: 0;
}
</style>
