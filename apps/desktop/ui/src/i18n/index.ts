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

export async function initLanguage(): Promise<Lang> {
  try {
    const resolved = await getLanguage();
    currentLang.value = resolved === 'vi' ? 'vi' : 'en';
  } catch {
    currentLang.value = 'en';
  }
  return currentLang.value;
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
