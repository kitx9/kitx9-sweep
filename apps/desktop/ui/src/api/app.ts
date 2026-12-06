import { invoke } from '@tauri-apps/api/core';
import type { Lang } from './types.gen';

export function getLanguage(): Promise<Lang> {
  return invoke<Lang>('get_language');
}
