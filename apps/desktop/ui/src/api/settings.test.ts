import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { getSettings, setSettings, type UserSettings } from './settings';

const settings: UserSettings = {
  schema: 'kitx9-sweep/settings@1',
  project_roots: ['/home/u/code'],
  exclusions: ['/home/u/.cache/keep'],
};

beforeEach(() => vi.mocked(invoke).mockReset());

it('invokes the settings commands with their arguments', async () => {
  vi.mocked(invoke).mockResolvedValue(settings);
  expect(await getSettings()).toEqual(settings);
  expect(await setSettings(settings)).toEqual(settings);
  expect(vi.mocked(invoke).mock.calls).toEqual([['get_settings'], ['set_settings', { settings }]]);
});
