import { ref } from 'vue';
import { getLanguage, setLanguage as setBackendLanguage } from '../api/app';
import type { Lang } from '../api/types.gen';
import en from './en.json';
import sharedEn from './shared/en.json';
import sharedVi from './shared/vi.json';
import vi from './vi.json';

type Messages = Record<string, unknown>;

const catalogs: Record<Lang, Messages> = { en, vi };
const sharedCatalogs: Record<Lang, Messages> = { en: sharedEn, vi: sharedVi };

export const currentLang = ref<Lang>('en');

function applyLanguage(lang: Lang): void {
  currentLang.value = lang;
  if (typeof document !== 'undefined') {
    document.documentElement.lang = lang;
  }
}

/**
 * The language the backend resolved at startup: the one chosen in this app
 * last time (the backend remembers it), else the environment and config.
 */
export async function initLanguage(): Promise<Lang> {
  try {
    const resolved = await getLanguage();
    applyLanguage(resolved === 'vi' ? 'vi' : 'en');
  } catch {
    applyLanguage('en');
  }
  return currentLang.value;
}

/**
 * Switches the UI language and tells the backend, which renders reasons,
 * costs, errors and the tray menu in it from then on and remembers the
 * choice. Resolves once the backend answered, so a caller can refetch its
 * data in the new language. The UI follows the choice even if the backend
 * call fails.
 */
export async function setLanguage(lang: Lang): Promise<void> {
  applyLanguage(lang);
  try {
    await setBackendLanguage(lang);
  } catch {
    // Outside the Tauri runtime, or the backend refused: the UI text still switches.
  }
  languageEpoch.value += 1;
}

/** Bumps after every language switch; pages watch it to refetch their data. */
export const languageEpoch = ref(0);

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

/** The plural category of `count` in the current language (`one` or `other`). */
export function pluralForm(count: number, lang: Lang = currentLang.value): 'one' | 'other' {
  try {
    return new Intl.PluralRules(lang).select(count) === 'one' ? 'one' : 'other';
  } catch {
    return count === 1 ? 'one' : 'other';
  }
}

/**
 * Like `t`, for a message that depends on a count: the catalogs hold
 * `<key>_one` and `<key>_other`, and `count` is also passed as a parameter
 * (named `count` unless `params` names it differently).
 */
export function tp(
  key: string,
  count: number,
  params: Record<string, string | number> = {},
): string {
  const merged = { count, ...params };
  const form = pluralForm(count);
  const specific = `${key}_${form}`;
  return t(form === 'one' && lookupAny(specific) ? specific : `${key}_other`, merged);
}

function lookupAny(key: string): boolean {
  return (
    lookup(catalogs[currentLang.value], key) !== undefined ||
    lookup(sharedCatalogs[currentLang.value], key) !== undefined ||
    lookup(catalogs.en, key) !== undefined
  );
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
