import { onScopeDispose, reactive, ref, shallowRef } from 'vue';
import { formatApiError } from '../api/errors';
import { getSettings, setSettings, type UserSettings } from '../api/settings';
import { t } from '../i18n';

const SAVED_MS = 2000;

/**
 * The user settings shared by the sections of the Settings page. `set_settings`
 * replaces the whole document, so every section changes this one copy, and
 * saves run one after another so that none of them drops another's change.
 */
export function useUserSettings() {
  const settings = shallowRef<UserSettings | null>(null);
  const loadError = ref<string | null>(null);
  const saveError = ref<string | null>(null);
  /** True for a moment after a successful save. */
  const saved = ref(false);
  let savedTimer: ReturnType<typeof setTimeout> | undefined;
  let queue: Promise<void> = Promise.resolve();

  async function load(): Promise<void> {
    loadError.value = null;
    try {
      settings.value = await getSettings();
    } catch (err) {
      loadError.value = formatApiError(err, t('settings.errorTitle'));
    }
  }

  /** Saves what `change` returns on top of the latest stored settings. */
  function update(change: (current: UserSettings) => Partial<UserSettings>): Promise<void> {
    queue = queue.then(async () => {
      const current = settings.value;
      if (!current) return;
      clearTimeout(savedTimer);
      saved.value = false;
      saveError.value = null;
      try {
        settings.value = await setSettings({ ...current, ...change(current) });
        saved.value = true;
        savedTimer = setTimeout(() => (saved.value = false), SAVED_MS);
      } catch (err) {
        saveError.value = formatApiError(err, t('settings.saveFailed'));
      }
    });
    return queue;
  }

  onScopeDispose(() => clearTimeout(savedTimer));

  return reactive({ settings, loadError, saveError, saved, load, update });
}

export type UserSettingsStore = ReturnType<typeof useUserSettings>;
