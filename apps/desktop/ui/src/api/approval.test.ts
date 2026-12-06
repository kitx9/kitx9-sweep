import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { approvalStatus } from './approval';

beforeEach(() => vi.mocked(invoke).mockReset());

it('approvalStatus invokes approval_status with hash', async () => {
  vi.mocked(invoke).mockResolvedValue({ attempts_left: 3, locked: false });
  expect(await approvalStatus('abc')).toEqual({ attempts_left: 3, locked: false });
  expect(invoke).toHaveBeenCalledWith('approval_status', { hash: 'abc' });
});
