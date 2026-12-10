import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: class {
    onmessage: (m: unknown) => void = () => {};
  },
}));

import { invoke } from '@tauri-apps/api/core';
import {
  cleanSelected,
  diskSpace,
  scanCancel,
  scanStream,
  type CleanProgress,
  type ScanProgress,
} from './consumer';

beforeEach(() => vi.mocked(invoke).mockReset());

it('scanStream passes a channel that forwards progress', async () => {
  const view = {
    schema: 'kitx9-sweep/scan@4',
    items: [],
    totals: { items: 0, bytes_logical: 0, bytes_reclaimable: 0, estimate: false },
    groups: [],
  };
  vi.mocked(invoke).mockResolvedValue(view);
  const seen: ScanProgress[] = [];
  expect(await scanStream((p) => seen.push(p))).toEqual(view);
  const [command, args] = vi.mocked(invoke).mock.calls[0] as [
    string,
    { onProgress: { onmessage: (p: ScanProgress) => void } },
  ];
  expect(command).toBe('scan_stream');
  const update = { done: 1, total: 3, current_label: 'Xcode build files', found_bytes: 4096 };
  args.onProgress.onmessage(update);
  expect(seen).toEqual([update]);
});

it('scanCancel invokes scan_cancel', async () => {
  vi.mocked(invoke).mockResolvedValue(undefined);
  await scanCancel();
  expect(invoke).toHaveBeenCalledWith('scan_cancel');
});

it('diskSpace invokes disk_space', async () => {
  const space = { total_bytes: 100, free_bytes: 10, mount: '/' };
  vi.mocked(invoke).mockResolvedValue(space);
  expect(await diskSpace()).toEqual(space);
  expect(invoke).toHaveBeenCalledWith('disk_space');
});

it('cleanSelected sends the ids and the check-first confirmation', async () => {
  const result = {
    run_id: 'run-1',
    moved_bytes: 4096,
    item_count: 1,
    skipped: [{ id: 'b', title: 'Unused Docker data', reason: 'Cleaned only by its own tool.' }],
    free_before: 10,
    free_after: 10,
  };
  vi.mocked(invoke).mockResolvedValue(result);
  const seen: CleanProgress[] = [];
  expect(await cleanSelected(['a', 'b'], true, (p) => seen.push(p))).toEqual(result);
  expect(invoke).toHaveBeenCalledWith('clean_selected', {
    itemIds: ['a', 'b'],
    confirmedCheckFirst: true,
    onProgress: expect.anything(),
  });
  const [, args] = vi.mocked(invoke).mock.calls[0] as [
    string,
    { onProgress: { onmessage: (p: CleanProgress) => void } },
  ];
  const update = { done: 1, total: 2, item_id: 'a', moved: true };
  args.onProgress.onmessage(update);
  expect(seen).toEqual([update]);
});
