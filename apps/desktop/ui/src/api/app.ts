import { invoke } from '@tauri-apps/api/core';
import type { Lang } from './types.gen';

export function getLanguage(): Promise<Lang> {
  return invoke<Lang>('get_language');
}

export function getHomeDir(): Promise<string | null> {
  return invoke<string | null>('get_home_dir');
}

export function setLanguage(lang: Lang): Promise<Lang> {
  return invoke<Lang>('set_language', { lang });
}
