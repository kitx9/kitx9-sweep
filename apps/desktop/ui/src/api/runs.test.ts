import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { listRuns, purgeTrash, undoRun } from './runs';

beforeEach(() => vi.mocked(invoke).mockReset());

it('listRuns invokes runs', async () => {
  vi.mocked(invoke).mockResolvedValue([]);
  expect(await listRuns()).toEqual([]);
  expect(invoke).toHaveBeenCalledWith('runs');
});

it('undoRun invokes undo with runId', async () => {
  vi.mocked(invoke).mockResolvedValue(undefined);
  await undoRun('run-1');
  expect(invoke).toHaveBeenCalledWith('undo', { runId: 'run-1' });
});

it('purgeTrash invokes purge', async () => {
  vi.mocked(invoke).mockResolvedValue(undefined);
  await purgeTrash();
  expect(invoke).toHaveBeenCalledWith('purge');
});
