import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { explain, scan } from './scan';

beforeEach(() => vi.mocked(invoke).mockReset());

it('scan invokes scan', async () => {
  const result = {
    schema: 'kitx9-sweep/scan@2',
    items: [],
    totals: { items: 0, bytes_logical: 0, bytes_reclaimable: 0, estimate: false },
  };
  vi.mocked(invoke).mockResolvedValue(result);
  expect(await scan()).toEqual(result);
  expect(invoke).toHaveBeenCalledWith('scan');
});

it('explain invokes explain with target', async () => {
  const result = {
    schema: 'kitx9-sweep/explain@2',
    path: '/tmp/cache',
    in_plan: false,
    reasons: [],
  };
  vi.mocked(invoke).mockResolvedValue(result);
  expect(await explain('item-1')).toEqual(result);
  expect(invoke).toHaveBeenCalledWith('explain', { target: 'item-1' });
});
