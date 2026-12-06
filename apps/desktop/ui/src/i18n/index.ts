import { ref } from 'vue';
import { getLanguage } from '../api/app';
import type { Lang } from '../api/types.gen';
import en from './en.json';
import sharedEn from './shared/en.json';
import sharedVi from './shared/vi.json';
import vi from './vi.json';

type Messages = Record<string, unknown>;

const catalogs: Record<Lang, Messages> = { en, vi };
const sharedCatalogs: Record<Lang, Messages> = { en: sharedEn, vi: sharedVi };

export const currentLang = ref<Lang>('en');

/** localStorage key for the language picked in the sidebar footer. */
export const LANG_STORAGE_KEY = 'kitx9-sweep.lang';

function storedLanguage(): Lang | null {
  try {
    const value = window.localStorage.getItem(LANG_STORAGE_KEY);
    return value === 'en' || value === 'vi' ? value : null;
  } catch {
    return null;
  }
}

function applyLanguage(lang: Lang): void {
  currentLang.value = lang;
  if (typeof document !== 'undefined') {
    document.documentElement.lang = lang;
  }
}

/**
 * The language the user picked in this app wins; otherwise the one the
 * backend resolved from the config and environment; English if neither.
 */
export async function initLanguage(): Promise<Lang> {
  const stored = storedLanguage();
  if (stored) {
    applyLanguage(stored);
    return stored;
  }
  try {
    const resolved = await getLanguage();
    applyLanguage(resolved === 'vi' ? 'vi' : 'en');
  } catch {
    applyLanguage('en');
  }
  return currentLang.value;
}

/** Switches the UI language and remembers the choice on this machine. */
export function setLanguage(lang: Lang): void {
  applyLanguage(lang);
  try {
    window.localStorage.setItem(LANG_STORAGE_KEY, lang);
  } catch {
    // Storage can be unavailable; the choice then lasts for this session only.
  }
}

function lookup(catalog: Messages, key: string): string | undefined {
  let node: unknown = catalog;
  for (const part of key.split('.')) {
    if (typeof node !== 'object' || node === null || !(part in node)) {
      return undefined;
    }
    node = (node as Record<string, unknown>)[part];
  }
  return typeof node === 'string' ? node : undefined;
}

export function t(key: string, params?: Record<string, string | number>): string {
  let value =
    lookup(catalogs[currentLang.value], key) ??
    lookup(sharedCatalogs[currentLang.value], key) ??
    lookup(catalogs.en, key) ??
    lookup(sharedCatalogs.en, key) ??
    key;
  if (params) {
    for (const [name, replacement] of Object.entries(params)) {
      value = value.replaceAll(`{${name}}`, String(replacement));
    }
  }
  return value;
}

export function formatBytes(bytes: number): string {
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  let value = bytes;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  return `${value.toFixed(1)} ${units[idx]}`;
}
