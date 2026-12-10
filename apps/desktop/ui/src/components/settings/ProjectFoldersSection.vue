<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { detectedProjectFolders, type UserSettings } from '../../api/settings';
import type { UserSettingsStore } from '../../composables/useUserSettings';
import { homeDir } from '../../format';
import { t } from '../../i18n';
import { Icon } from '../icons';
import Badge from '../ui/Badge.vue';
import FolderList from './FolderList.vue';
import SettingsGroup from './SettingsGroup.vue';

const props = defineProps<{ store: UserSettingsStore }>();

// `null` until the engine has answered: adding before that would save a list
// without the auto-detected folders.
const detected = ref<string[] | null>(null);
const homeRefused = ref(false);

const saved = computed(() => props.store.settings?.project_roots ?? []);
const usingDefaults = computed(() => saved.value.length === 0);
const folders = computed(() => (usingDefaults.value ? (detected.value ?? []) : saved.value));

// An empty saved list means "auto-detected", so removing the only row when it
// is an auto-detected folder would bring it straight back.
const locked = computed(() => {
  const [only, ...rest] = folders.value;
  if (only === undefined || rest.length > 0 || !detected.value?.includes(only)) return null;
  return { path: only, reason: t('settings.projectFolders.keepOne') };
});

/** The list as shown: the first change copies the detected folders into it. */
function shownIn(settings: UserSettings): string[] {
  return settings.project_roots?.length ? settings.project_roots : (detected.value ?? []);
}

/** Whether `path` is the home folder or one that contains it. */
function containsHome(path: string): boolean {
  if (!homeDir.value) return false;
  const trim = (p: string) => p.replace(/[/\\]+$/, '');
  const home = trim(homeDir.value);
  const folder = trim(path);
  return home === folder || home.startsWith(`${folder}/`) || home.startsWith(`${folder}\\`);
}

function add(path: string): void {
  homeRefused.value = containsHome(path);
  if (homeRefused.value || folders.value.includes(path)) return;
  void props.store.update((s) => ({ project_roots: [...new Set([...shownIn(s), path])] }));
}

function remove(path: string): void {
  homeRefused.value = false;
  void props.store.update((s) => ({ project_roots: shownIn(s).filter((p) => p !== path) }));
}

function reset(): void {
  homeRefused.value = false;
  void props.store.update(() => ({ project_roots: [] }));
}

onMounted(async () => {
  try {
    detected.value = await detectedProjectFolders();
  } catch {
    detected.value = [];
  }
});
</script>

<template>
  <SettingsGroup :title="t('settings.projectFolders.title')" data-section="project-folders">
    <FolderList
      :paths="folders"
      :label="t('settings.projectFolders.title')"
      :remove-label="(path) => t('settings.projectFolders.remove', { path })"
      :add-label="t('settings.projectFolders.add')"
      :empty-text="detected === null ? undefined : t('settings.projectFolders.empty')"
      :locked="locked"
      :add-disabled="detected === null"
      @add="add"
      @remove="remove"
    >
      <template #icon>
        <Icon name="folder" class="shrink-0 text-accent" />
      </template>
      <template #meta="{ path }">
        <Badge v-if="detected?.includes(path)" data-testid="folder-detected">
          {{ t('settings.projectFolders.autoDetected') }}
        </Badge>
        <span v-else-if="detected" class="shrink-0 text-caption text-subtle" data-testid="folder-added">
          {{ t('settings.projectFolders.addedByYou') }}
        </span>
      </template>
      <template #actions>
        <Transition name="kx-collapse">
          <button
            v-if="!usingDefaults"
            type="button"
            class="truncate rounded-control text-caption text-accent hover:underline"
            data-testid="reset-folders"
            @click="reset"
          >
            {{ t('settings.projectFolders.reset') }}
          </button>
        </Transition>
      </template>
    </FolderList>
    <template #footnote>
      <p>{{ t('settings.projectFolders.hint') }} {{ t('settings.projectFolders.recentNote') }}</p>
      <p v-if="homeRefused" role="alert" class="mt-1 text-danger" data-testid="home-refused">
        {{ t('settings.projectFolders.homeRefused') }}
      </p>
    </template>
  </SettingsGroup>
</template>
