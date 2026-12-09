import { invoke } from '@tauri-apps/api/core';
import type { UserSettings } from './types.gen';

// `UserSettings` is generated from the core `settings` schema; the engine
// validates every path and owns how exclusions feed the protected list.
export type { UserSettings };

/** The stored settings; the defaults when none are stored. */
export function getSettings(): Promise<UserSettings> {
  return invoke<UserSettings>('get_settings');
}

/** Validates and stores the settings, replacing the previous ones. Paths must be absolute. */
export function setSettings(settings: UserSettings): Promise<UserSettings> {
  return invoke<UserSettings>('set_settings', { settings });
}
