<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { getFullDiskAccess, openFullDiskAccessSettings, type FullDiskAccessState } from '../../api/system';
import { useFullDiskAccessPrompt } from '../../composables/useFullDiskAccessPrompt';
import { t } from '../../i18n';
import Button from '../ui/Button.vue';
import SettingsRow from './SettingsRow.vue';

const { visible: sheetVisible, open: openSheet } = useFullDiskAccessPrompt();

// `null` until the probe answers, and when it cannot run: the row then stays
// away rather than guess.
const state = ref<FullDiskAccessState | null>(null);
const openFailed = ref(false);
const shown = computed(() => state.value === 'granted' || state.value === 'denied');
const granted = computed(() => state.value === 'granted');

async function check(): Promise<void> {
  try {
    state.value = await getFullDiskAccess();
  } catch {
    // Keep the last answer; the next focus tries again.
  }
}

/** While access is off the sheet explains the steps; once on, go straight there. */
async function open(): Promise<void> {
  openFailed.value = false;
  if (!granted.value) {
    openSheet();
    return;
  }
  try {
    await openFullDiskAccessSettings();
  } catch {
    openFailed.value = true;
  }
}

// The switch is flipped outside the app: look again on return, and when the
// sheet closes.
watch(sheetVisible, (visible) => {
  if (!visible) void check();
});
onMounted(() => {
  window.addEventListener('focus', check);
  void check();
});
onBeforeUnmount(() => window.removeEventListener('focus', check));
</script>

<template>
  <SettingsRow v-if="shown" :label="t('settings.fda.label')" data-row="full-disk-access">
    <span v-if="openFailed" role="alert" class="text-caption text-danger">{{ t('fda.openFailed') }}</span>
    <span class="flex shrink-0 items-center gap-1.5 text-caption text-muted" data-testid="fda-state">
      <span class="size-2 rounded-full" :class="granted ? 'bg-ok-solid' : 'bg-pending-solid'" aria-hidden="true" />
      {{ granted ? t('settings.fda.on') : t('settings.fda.off') }}
    </span>
    <Button size="sm" data-testid="fda-open" @click="open">{{ t('settings.fda.open') }}</Button>
  </SettingsRow>
</template>
