import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { getHomeDir, getLanguage, setLanguage } from './app';

beforeEach(() => vi.mocked(invoke).mockReset());

it('getLanguage invokes get_language', async () => {
  vi.mocked(invoke).mockResolvedValue('vi');
  expect(await getLanguage()).toBe('vi');
  expect(invoke).toHaveBeenCalledWith('get_language');
});

it('getHomeDir invokes get_home_dir', async () => {
  vi.mocked(invoke).mockResolvedValue('/home/u');
  expect(await getHomeDir()).toBe('/home/u');
  expect(invoke).toHaveBeenCalledWith('get_home_dir');
});

it('setLanguage invokes set_language with the code', async () => {
  vi.mocked(invoke).mockResolvedValue('vi');
  expect(await setLanguage('vi')).toBe('vi');
  expect(invoke).toHaveBeenCalledWith('set_language', { lang: 'vi' });
});
