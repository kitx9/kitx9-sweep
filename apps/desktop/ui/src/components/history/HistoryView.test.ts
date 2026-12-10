import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { PurgeReport, RunSummary, UndoReport } from '../../api/runs';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { currentLang } from '../../i18n';
import viCatalog from '../../i18n/vi.json';
import HistoryView from './HistoryView.vue';

const viHistory = viCatalog.history;

const NOW = 1_796_600_000_000;
const MINUTE_MS = 60_000;
const HOUR_MS = 3_600_000;
const DAY_MS = 86_400_000;

const sampleRuns: RunSummary[] = [
  {
    id: 'run-2026-03',
    started_at: NOW - 2 * HOUR_MS,
    finished_at: NOW - 2 * HOUR_MS + 4_000,
    plan_hash: 'c'.repeat(64),
    approved_by: 'gui',
    items: 3,
    freed: 0,
    pending_trash: 4 * 1024 * 1024,
    status: 'completed',
    undone: false,
  },
  {
    id: 'run-2026-02',
    started_at: NOW - DAY_MS - 30 * MINUTE_MS,
    finished_at: NOW - DAY_MS - 29 * MINUTE_MS,
    plan_hash: 'b'.repeat(64),
    approved_by: 'tty',
    items: 1,
    freed: 2048,
    pending_trash: 0,
    status: 'completed',
    undone: false,
  },
  {
    id: 'run-2026-01',
    started_at: NOW - 4 * DAY_MS,
    finished_at: NOW - 4 * DAY_MS + 1_000,
    plan_hash: 'a'.repeat(64),
    approved_by: 'policy',
    items: 2,
    freed: 0,
    pending_trash: 0,
    status: 'undone',
    undone: true,
  },
];

async function mountHistory() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/:p(.*)*', component: { template: '<div />' } }],
  });
  await router.push('/history');
  await router.isReady();
  const wrapper = mount(HistoryView, { global: { plugins: [router] } });
  await flushPromises();
  return wrapper;
}

describe('HistoryView', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    currentLang.value = 'en';
    vi.mocked(invoke).mockReset();
  });

  afterEach(() => {
    currentLang.value = 'en';
    vi.useRealTimers();
  });

  it('renders one plain row per run without hashes or run ids', async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ schema: 'kitx9-sweep/runs@1', runs: sampleRuns });

    const wrapper = await mountHistory();
    const rows = wrapper.findAll('[data-part="history-row"]');
    expect(rows).toHaveLength(3);

    // Row 0: in-app clean with pending trash
    expect(rows[0]!.get('[data-part="moved-size"]').text()).toBe('~4.19 MB moved to Trash');
    expect(rows[0]!.get('[data-part="item-count"]').text()).toBe('3 items');
    expect(rows[0]!.get('[data-part="approval-label"]').text()).toBe('In app');
    expect(rows[0]!.get('[data-part="relative-date"]').text()).toBe('2 hours ago');
    expect(rows[0]!.get('[data-part="pending-trash"]').text()).toBe('~4.19 MB still in Trash');

    // Row 1: agent clean with code, nothing left in Trash
    expect(rows[1]!.get('[data-part="moved-size"]').text()).toBe('~2.05 KB moved to Trash');
    expect(rows[1]!.get('[data-part="item-count"]').text()).toBe('1 item');
    expect(rows[1]!.get('[data-part="approval-label"]').text()).toBe('By an agent');
    expect(rows[1]!.get('[data-part="relative-date"]').text()).toBe('Yesterday');
    expect(rows[1]!.get('[data-part="pending-trash"]').text()).toBe('Nothing left in Trash');

    // Row 2: auto-approve clean that was undone
    expect(rows[2]!.get('[data-part="approval-label"]').text()).toBe('By an agent, automatically');
    expect(rows[2]!.get('[data-part="relative-date"]').text()).toBe('4 days ago');
    expect(rows[2]!.get('[data-part="status-undone"]').text()).toBe('Undone');

    // Plain view: never leaks hashes or internal run IDs
    expect(wrapper.text()).not.toContain('run-2026-03');
    expect(wrapper.text()).not.toContain('c'.repeat(16));

    // Technical details link points to /advanced/runs
    const detailsLink = wrapper.get('[data-part="technical-details"]');
    expect(detailsLink.text()).toBe('Technical details');
    expect(detailsLink.attributes('href')).toBe('/advanced/runs');
  });

  it('shows Undo only for runs with pending trash and displays the outcome inline', async () => {
    const afterUndoRuns: RunSummary[] = [
      { ...sampleRuns[0]!, pending_trash: 0, status: 'undone', undone: true },
      sampleRuns[1]!,
      sampleRuns[2]!,
    ];
    const undoReport: UndoReport = {
      schema: 'kitx9-sweep/undo@1',
      run_id: 'run-2026-03',
      status: 'undone',
      restored_count: 2,
      gone_count: 1,
      not_undoable_count: 0,
      skipped_count: 0,
      failed_count: 0,
      entries: [],
    };

    vi.mocked(invoke)
      .mockResolvedValueOnce({ schema: 'kitx9-sweep/runs@1', runs: sampleRuns })
      .mockResolvedValueOnce(undoReport)
      .mockResolvedValueOnce({ schema: 'kitx9-sweep/runs@1', runs: afterUndoRuns });

    const wrapper = await mountHistory();
    const rows = wrapper.findAll('[data-part="history-row"]');

    // Only row 0 has pending_trash > 0 and !undone
    expect(rows[0]!.find('[data-action="undo"]').exists()).toBe(true);
    expect(rows[1]!.find('[data-action="undo"]').exists()).toBe(false);
    expect(rows[2]!.find('[data-action="undo"]').exists()).toBe(false);

    await rows[0]!.get('[data-action="undo"]').trigger('click');
    await flushPromises();

    expect(invoke).toHaveBeenCalledWith('undo', { runId: 'run-2026-03' });
    const updatedRows = wrapper.findAll('[data-part="history-row"]');
    expect(updatedRows[0]!.find('[data-action="undo"]').exists()).toBe(false);
    const outcome = updatedRows[0]!.get('[data-part="undo-outcome"]');
    expect(outcome.text()).toContain('Restored 2 items.');
    expect(outcome.text()).toContain('1 item was already gone from Trash.');
  });

  it('requires inline confirmation before emptying Trash and says it cannot be undone', async () => {
    const afterPurgeRuns: RunSummary[] = [
      { ...sampleRuns[0]!, pending_trash: 0 },
      sampleRuns[1]!,
      sampleRuns[2]!,
    ];
    const purgeReport: PurgeReport = {
      schema: 'kitx9-sweep/purge@2',
      purged_items: 3,
      freed_bytes: 4 * 1024 * 1024,
      skipped_young: 1,
      skipped_identity: 0,
      gone: 0,
      skipped_runs: [],
    };

    vi.mocked(invoke)
      .mockResolvedValueOnce({ schema: 'kitx9-sweep/runs@1', runs: sampleRuns })
      .mockResolvedValueOnce(purgeReport)
      .mockResolvedValueOnce({ schema: 'kitx9-sweep/runs@1', runs: afterPurgeRuns });

    const wrapper = await mountHistory();
    const emptyBtn = wrapper.get('[data-action="empty-trash"]');
    expect((emptyBtn.element as HTMLButtonElement).disabled).toBe(false);

    // Open inline confirm; purge must not run yet.
    await emptyBtn.trigger('click');
    const confirmBox = wrapper.get('[data-part="purge-confirm"]');
    expect(confirmBox.text()).toContain('cannot be undone');
    expect(invoke).toHaveBeenCalledTimes(1);

    // Cancel closes the inline confirm without invoking purge.
    await confirmBox.get('[data-action="purge-cancel"]').trigger('click');
    expect(wrapper.find('[data-part="purge-confirm"]').exists()).toBe(false);
    expect(invoke).toHaveBeenCalledTimes(1);

    // Re-open and confirm triggers purge and reloads runs.
    await emptyBtn.trigger('click');
    await wrapper.get('[data-action="purge-confirm"]').trigger('click');
    await flushPromises();

    expect(invoke).toHaveBeenCalledWith('purge');
    expect(wrapper.find('[data-part="purge-confirm"]').exists()).toBe(false);
    const result = wrapper.get('[data-part="purge-result"]');
    expect(result.text()).toContain('Permanently removed 3 items (4.19 MB).');
    expect(result.text()).toContain('Kept 1 recent item');
    expect((wrapper.get('[data-action="empty-trash"]').element as HTMLButtonElement).disabled).toBe(
      true,
    );
  });

  it('renders empty state with a link to Smart Scan and Technical details link', async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ schema: 'kitx9-sweep/runs@1', runs: [] });

    const wrapper = await mountHistory();
    expect(wrapper.text()).toContain('No cleans yet');

    const scanLink = wrapper.get('[data-action="empty-scan-link"]');
    expect(scanLink.attributes('href')).toBe('/');

    const detailsLink = wrapper.get('[data-part="technical-details"]');
    expect(detailsLink.attributes('href')).toBe('/advanced/runs');
    expect((wrapper.get('[data-action="empty-trash"]').element as HTMLButtonElement).disabled).toBe(
      true,
    );
  });

  it('renders localized Vietnamese strings and handles load errors with retry', async () => {
    currentLang.value = 'vi';
    vi.mocked(invoke)
      .mockRejectedValueOnce({
        schema: 'kitx9-sweep/error@3',
        code: 'internal',
        exit_code: 1,
        message: 'Disk read failed',
      })
      .mockResolvedValueOnce({ schema: 'kitx9-sweep/runs@1', runs: [sampleRuns[0]!] });

    const wrapper = await mountHistory();
    expect(wrapper.find('[role="alert"]').exists()).toBe(true);
    expect(wrapper.text()).toContain(viHistory.errorTitle);

    await wrapper.get('[role="alert"] button').trigger('click');
    await flushPromises();

    const row = wrapper.get('[data-part="history-row"]');
    expect(row.get('[data-part="moved-size"]').text()).toBe(viHistory.movedToTrash.replace('{size}', '4.19 MB'));
    expect(row.get('[data-part="approval-label"]').text()).toBe(viHistory.approved.app);
    expect(row.get('[data-part="relative-date"]').text()).toBe(viHistory.relative.hoursAgo_other.replace('{count}', '2'));
    expect(wrapper.get('[data-part="technical-details"]').text()).toBe(viHistory.technicalDetails);
  });

  it('opens the items of a run, each with a "Show in folder" button for where it is now', async () => {
    const entry = (id: string, name: string, state?: object) => ({
      item_id: id,
      path: `/home/u/${name}`,
      outcome: 'trashed',
      ticket: {
        bytes_reclaimable: 2048,
        original_path: `/home/u/${name}`,
        trash_path: `/home/u/.Trash/${name}`,
        trashed_at: NOW,
        ...(state ? { state } : {}),
      },
    });
    const detail = {
      ...sampleRuns[0]!,
      schema: 'kitx9-sweep/run-detail@1',
      entries: [
        entry('a', 'target'),
        entry('b', 'node_modules', { kind: 'restored', at: NOW }),
        entry('c', 'dist', { kind: 'purged', at: NOW, freed_bytes: 1 }),
        { item_id: 'd', path: '/home/u/x', outcome: 'skipped', reason: 'held' },
      ],
    };
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === 'runs') return { schema: 'kitx9-sweep/runs@1', runs: sampleRuns };
      if (cmd === 'run_detail') return detail;
      if (cmd === 'path_exists') return !(args as { path: string }).path.endsWith('target');
      return undefined;
    });

    const wrapper = await mountHistory();
    const first = wrapper.findAll('[data-part="history-row"]')[0]!;
    expect(first.find('[data-part="run-items"]').exists()).toBe(false);
    await first.get('[data-action="toggle-items"]').trigger('click');
    await flushPromises();

    expect(invoke).toHaveBeenCalledWith('run_detail', { runId: 'run-2026-03' });
    const items = first.findAll('[data-part="run-item"]');
    expect(items.map((li) => li.find('span').text())).toEqual(['target', 'node_modules', 'dist']);

    // In the Trash: shown there. Restored: shown at the original place. Purged: nothing to show.
    expect(invoke).toHaveBeenCalledWith('path_exists', {
      path: '/home/u/.Trash/target',
      runId: 'run-2026-03',
    });
    expect(invoke).toHaveBeenCalledWith('path_exists', {
      path: '/home/u/node_modules',
      runId: 'run-2026-03',
    });
    const buttons = items.map((li) => li.get('[data-action="reveal"]'));
    expect(buttons[0]!.attributes('aria-label')).toBe('Show target in folder');
    // `target` is gone and `dist` has no path: both are off; the restored one is on.
    expect(buttons[0]!.attributes('disabled')).toBeDefined();
    expect(buttons[1]!.attributes('disabled')).toBeUndefined();
    expect(buttons[2]!.attributes('disabled')).toBeDefined();

    await buttons[1]!.trigger('click');
    expect(invoke).toHaveBeenCalledWith('reveal_path', {
      path: '/home/u/node_modules',
      runId: 'run-2026-03',
    });

    await first.get('[data-action="toggle-items"]').trigger('click');
    expect(first.find('[data-part="run-items"]').exists()).toBe(false);
  });
});
