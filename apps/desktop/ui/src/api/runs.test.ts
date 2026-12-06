import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import {
  getRunDetail,
  listRuns,
  purgeTrash,
  undoRun,
  type PurgeReport,
  type RunDetail,
  type UndoReport,
} from './runs';

beforeEach(() => vi.mocked(invoke).mockReset());

it('listRuns invokes runs', async () => {
  vi.mocked(invoke).mockResolvedValue([]);
  expect(await listRuns()).toEqual([]);
  expect(invoke).toHaveBeenCalledWith('runs');
});

it('getRunDetail invokes run_detail with runId', async () => {
  const detail: RunDetail = {
    schema: 'kitx9-sweep/run-detail@1',
    id: 'run-1',
    started_at: 1_796_515_200_000,
    plan_hash: 'a'.repeat(64),
    approved_by: 'gui',
    items: 1,
    freed: 0,
    pending_trash: 1024,
    status: 'completed',
    undone: false,
    entries: [],
  };
  vi.mocked(invoke).mockResolvedValue(detail);
  expect(await getRunDetail('run-1')).toEqual(detail);
  expect(invoke).toHaveBeenCalledWith('run_detail', { runId: 'run-1' });
});

it('undoRun invokes undo with runId', async () => {
  const report: UndoReport = {
    schema: 'kitx9-sweep/undo@1',
    run_id: 'run-1',
    status: 'undone',
    restored_count: 1,
    gone_count: 0,
    not_undoable_count: 0,
    failed_count: 0,
    entries: [],
  };
  vi.mocked(invoke).mockResolvedValue(report);
  expect(await undoRun('run-1')).toEqual(report);
  expect(invoke).toHaveBeenCalledWith('undo', { runId: 'run-1' });
});

it('purgeTrash invokes purge with optional arguments', async () => {
  const report: PurgeReport = {
    schema: 'kitx9-sweep/purge@1',
    purged_items: 2,
    freed_bytes: 4096,
    skipped_young: 1,
  };
  vi.mocked(invoke).mockResolvedValue(report);

  expect(await purgeTrash()).toEqual(report);
  expect(invoke).toHaveBeenCalledWith('purge', {});

  expect(await purgeTrash({ now: true, retentionHours: 24 })).toEqual(report);
  expect(invoke).toHaveBeenCalledWith('purge', { now: true, retentionHours: 24 });
});
