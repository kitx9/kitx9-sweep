<script setup lang="ts">
import { Icon } from '../icons';
import { computed } from 'vue';
import type { UserSettingsStore } from '../../composables/useUserSettings';
import { t } from '../../i18n';
import Card from '../ui/Card.vue';
import FolderList from './FolderList.vue';

const props = defineProps<{ store: UserSettingsStore }>();

const folders = computed(() => props.store.settings?.exclusions ?? []);

function add(path: string): void {
  if (folders.value.includes(path)) return;
  void props.store.update((s) => ({ exclusions: [...new Set([...(s.exclusions ?? []), path])] }));
}

function remove(path: string): void {
  void props.store.update((s) => ({ exclusions: (s.exclusions ?? []).filter((p) => p !== path) }));
}
</script>

<template>
  <Card
    :title="t('settings.exclusions.title')"
    :subtitle="t('settings.exclusions.hint')"
    flush
    data-section="exclusions"
  >
    <FolderList
      :paths="folders"
      :remove-label="(path) => t('settings.exclusions.remove', { path })"
      :add-label="t('settings.exclusions.add')"
      :empty-text="t('settings.exclusions.empty')"
      @add="add"
      @remove="remove"
    >
      <template #icon>
        <Icon name="ban" class="shrink-0 text-muted" />
      </template>
    </FolderList>
  </Card>
</template>
