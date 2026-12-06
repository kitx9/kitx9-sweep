import { getCurrentWindow } from '@tauri-apps/api/window';
import { computed, ref } from 'vue';

/** What the user picked in the header. */
export type ThemePreference = 'system' | 'light' | 'dark';
/** What is actually painted. */
export type ResolvedTheme = 'light' | 'dark';

export const THEME_STORAGE_KEY = 'kitx9-sweep.theme';
export const THEME_PREFERENCES: readonly ThemePreference[] = ['system', 'light', 'dark'];

const DARK_QUERY = '(prefers-color-scheme: dark)';

const preference = ref<ThemePreference>('system');
const systemDark = ref(false);
const resolved = computed<ResolvedTheme>(() =>
  preference.value === 'system' ? (systemDark.value ? 'dark' : 'light') : preference.value,
);

let media: MediaQueryList | null = null;
let stopMedia: (() => void) | null = null;

function isPreference(value: unknown): value is ThemePreference {
  return value === 'system' || value === 'light' || value === 'dark';
}

function readStored(): ThemePreference {
  try {
    const value = window.localStorage.getItem(THEME_STORAGE_KEY);
    return isPreference(value) ? value : 'system';
  } catch {
    return 'system';
  }
}

function writeStored(value: ThemePreference): void {
  try {
    window.localStorage.setItem(THEME_STORAGE_KEY, value);
  } catch {
    // Storage can be unavailable; the choice then lasts for this session only.
  }
}

function paint(): void {
  const root = document.documentElement;
  root.dataset.theme = resolved.value;
  root.style.colorScheme = resolved.value;
}

/**
 * Tells the native window the chosen theme (`null` follows the system), so
 * the title bar, traffic lights and the sidebar material match the page.
 * Outside the Tauri runtime there is no window to tell.
 */
function syncWindow(): void {
  try {
    const value = preference.value === 'system' ? null : preference.value;
    void getCurrentWindow()
      .setTheme(value)
      .catch(() => {});
  } catch {
    // Not running inside Tauri.
  }
}

function watchSystem(): void {
  stopMedia?.();
  stopMedia = null;
  media = typeof window.matchMedia === 'function' ? window.matchMedia(DARK_QUERY) : null;
  systemDark.value = media?.matches ?? false;
  if (!media) {
    return;
  }
  const onChange = (event: MediaQueryListEvent) => {
    systemDark.value = event.matches;
    paint();
  };
  media.addEventListener('change', onChange);
  const current = media;
  stopMedia = () => current.removeEventListener('change', onChange);
}

/**
 * Reads the remembered choice, follows `prefers-color-scheme` for System and
 * paints `data-theme` on <html>. Call once before mounting the app.
 */
export function initTheme(): void {
  preference.value = readStored();
  watchSystem();
  paint();
  syncWindow();
}

/** Stops following the system setting (tests). */
export function disposeTheme(): void {
  stopMedia?.();
  stopMedia = null;
  media = null;
}

export function useTheme() {
  function setTheme(value: ThemePreference): void {
    preference.value = value;
    writeStored(value);
    paint();
    syncWindow();
  }

  return {
    preference: computed(() => preference.value),
    resolved,
    setTheme,
  };
}
