import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { PurgeReport, RunSummary, UndoReport } from '../../api/runs';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { toolbarTextFor } from '../../composables/useToolbar';
import { currentLang } from '../../i18n';
import viCatalog from '../../i18n/vi.json';
import UndoToast from '../cleaned/UndoToast.vue';
import HistoryView from './HistoryView.vue';
import { daySection } from './historyHelpers';

const viHistory = viCatalog.history;

// Noon, local time, so "Today" and "Yesterday" hold in any time zone.
const NOW = new Date(2026, 11, 8, 12, 0, 0).getTime();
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
    pending_trash: 4 * 1000 * 1000,
    status: 'completed',
    undone: false,
  },
  {
    id: 'run-2026-02',
    started_at: NOW - DAY_MS,
    finished_at: NOW - DAY_MS + 1_000,
    plan_hash: 'b'.repeat(64),
    approved_by: 'tty',
    items: 1,
    freed: 2000,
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

const entry = (id: string, name: string, state?: object) => ({
  item_id: id,
  path: `/home/u/${name}`,
  outcome: 'trashed',
  ticket: {
    bytes_reclaimable: 2000,
    original_path: `/home/u/${name}`,
    trash_path: `/home/u/.Trash/${name}`,
    trashed_at: NOW,
    ...(state ? { state } : {}),
  },
});

const detailOf = (runId: string, entries: object[]) => ({
  ...sampleRuns.find((run) => run.id === runId)!,
  schema: 'kitx9-sweep/run-detail@1',
  entries,
});

type Handler = (args: Record<string, string>) => unknown;

/** Answers commands by name; the restored run's entries are always there. */
function mockCommands(handlers: Record<string, Handler> = {}): void {
  const all: Record<string, Handler> = {
    runs: () => ({ schema: 'kitx9-sweep/runs@1', runs: sampleRuns }),
    run_detail: ({ runId }) =>
      detailOf(runId!, [entry('a', 'a', { kind: 'restored', at: NOW }), entry('b', 'b', { kind: 'restored', at: NOW })]),
    path_exists: () => true,
    ...handlers,
  };
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const handler = all[cmd];
    if (!handler) throw new Error(`not mocked: ${cmd}`);
    return handler((args ?? {}) as Record<string, string>);
  });
}

async function mountHistory() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/:p(.*)*', name: 'history', component: { template: '<div />' } }],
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
    useCleanFlow().reset();
    vi.mocked(invoke).mockReset();
    mockCommands();
  });

  afterEach(() => {
    currentLang.value = 'en';
    vi.useRealTimers();
  });

  it('groups runs by day, each with its source, size and status capsule', async () => {
    const wrapper = await mountHistory();

    const sections = wrapper.findAll('[data-section]');
    expect(sections.map((s) => s.get('h2').text())).toEqual(['Today', 'Yesterday', 'Earlier']);

    const rows = wrapper.findAll('[data-part="history-row"]');
    expect(rows).toHaveLength(3);
    const text = (row: number, part: string) => rows[row]!.get(`[data-part="${part}"]`).text();

    expect(text(0, 'moved-size')).toBe('~4 MB moved to Trash');
    expect(text(0, 'item-count')).toBe('3 items');
    expect(text(0, 'approval-label')).toBe('In the app');
    expect(text(0, 'run-time')).toBe('10:00 AM');
    expect(text(0, 'status')).toBe('In Trash');

    expect(text(1, 'moved-size')).toBe('~2 KB moved to Trash');
    expect(text(1, 'item-count')).toBe('1 item');
    expect(text(1, 'approval-label')).toBe('By an agent');
    expect(text(1, 'status')).toBe('Emptied');

    // A restored run counts nothing any more: its size comes from its entries.
    expect(text(2, 'moved-size')).toBe('~4 KB moved to Trash');
    expect(text(2, 'approval-label')).toBe('By an agent, automatically');
    expect(text(2, 'run-time')).toBe('Dec 4');
    expect(text(2, 'status')).toBe('Restored');

    expect(toolbarTextFor('history').subtitle).toBe('~4 MB from 1 clean is in Trash');
    // Never leaks hashes or internal run ids.
    expect(wrapper.text()).not.toContain('run-2026-03');
    expect(wrapper.text()).not.toContain('c'.repeat(16));
    expect(wrapper.get('[data-part="technical-details"]').attributes('href')).toBe('/advanced/runs');
  });

  it('says how many items a clean held when its size cannot be read', async () => {
    mockCommands({
      run_detail: () => {
        throw new Error('gone');
      },
    });
    const wrapper = await mountHistory();
    const restored = wrapper.findAll('[data-part="history-row"]')[2]!;
    expect(restored.get('[data-part="moved-size"]').text()).toBe('Clean of 2 items');
  });

  it('offers Undo only while a run is in Trash and says what came back', async () => {
    let undone = false;
    mockCommands({
      runs: () => ({
        schema: 'kitx9-sweep/runs@1',
        runs: undone
          ? [{ ...sampleRuns[0]!, pending_trash: 0, status: 'undone', undone: true }, ...sampleRuns.slice(1)]
          : sampleRuns,
      }),
      undo: () => {
        undone = true;
        return {
          schema: 'kitx9-sweep/undo@1',
          run_id: 'run-2026-03',
          status: 'undone',
          restored_count: 2,
          gone_count: 1,
          not_undoable_count: 0,
          skipped_count: 0,
          failed_count: 0,
          entries: [],
        } satisfies Partial<UndoReport> & Record<string, unknown>;
      },
    });
    // The last clean of this session is the run being undone.
    useCleanFlow().setResult({ run_id: 'run-2026-03', moved_bytes: 1, item_count: 3, skipped: [], free_before: 0, free_after: 0 });

    const wrapper = await mountHistory();
    const rows = wrapper.findAll('[data-part="history-row"]');
    expect(rows.map((row) => row.find('[data-action="undo"]').exists())).toEqual([true, false, false]);

    await rows[0]!.get('[data-action="undo"]').trigger('click');
    await flushPromises();

    expect(invoke).toHaveBeenCalledWith('undo', { runId: 'run-2026-03' });
    const first = wrapper.findAll('[data-part="history-row"]')[0]!;
    expect(first.find('[data-action="undo"]').exists()).toBe(false);
    expect(first.get('[data-part="status"]').text()).toBe('Restored');
    const toast = wrapper.get('[data-part="toast"]');
    expect(toast.text()).toContain('Restored 2 items.');
    expect(toast.text()).toContain('1 item was already gone from Trash.');
    // The Undo toast has nothing left to offer.
    expect(useCleanFlow().state.undoOffer).toBeNull();
    expect(toolbarTextFor('history').subtitle).toBe('Nothing from this app is in Trash');

    // The toast leaves by itself.
    vi.advanceTimersByTime(10_000);
    await flushPromises();
    expect(wrapper.find('[data-part="toast"]').exists()).toBe(false);
  });

  it('reads the list again after an Undo from the Undo toast', async () => {
    let undone = false;
    mockCommands({
      runs: () => ({
        schema: 'kitx9-sweep/runs@1',
        runs: undone
          ? [{ ...sampleRuns[0]!, pending_trash: 0, status: 'undone', undone: true }, ...sampleRuns.slice(1)]
          : sampleRuns,
      }),
      undo: () => {
        undone = true;
        return { run_id: 'run-2026-03', restored_count: 3, gone_count: 0, not_undoable_count: 0, skipped_count: 0, failed_count: 0, entries: [] };
      },
    });
    // After Done the flow keeps only the offer, not the result.
    const flow = useCleanFlow();
    flow.setResult({ run_id: 'run-2026-03', moved_bytes: 1, item_count: 3, skipped: [], free_before: 0, free_after: 0 });
    flow.finish();

    const wrapper = await mountHistory();
    const undoToast = mount(UndoToast);
    await undoToast.get('[data-action="toast-undo"]').trigger('click');
    await flushPromises();

    expect(wrapper.findAll('[data-part="status"]')[0]!.text()).toBe('Restored');
    expect(wrapper.find('[data-action="undo"]').exists()).toBe(false);
    undoToast.unmount();
  });

  it('keeps a failed Undo on its row until dismissed', async () => {
    mockCommands({
      undo: () => {
        throw { schema: 'kitx9-sweep/error@3', code: 'internal', exit_code: 1, message: 'Could not restore' };
      },
    });
    const wrapper = await mountHistory();
    const first = wrapper.findAll('[data-part="history-row"]')[0]!;
    await first.get('[data-action="undo"]').trigger('click');
    await flushPromises();

    expect(first.get('[data-part="undo-failure"]').text()).toContain('Could not restore');
    await first.get('[data-action="dismiss-failure"]').trigger('click');
    expect(first.find('[data-part="undo-failure"]').exists()).toBe(false);
  });

  it('asks in a sheet before emptying Trash and says it cannot be undone', async () => {
    let purged = false;
    mockCommands({
      runs: () => ({
        schema: 'kitx9-sweep/runs@1',
        runs: purged ? [{ ...sampleRuns[0]!, pending_trash: 0 }, ...sampleRuns.slice(1)] : sampleRuns,
      }),
      purge: () => {
        purged = true;
        return {
          schema: 'kitx9-sweep/purge@2',
          purged_items: 3,
          freed_bytes: 4 * 1000 * 1000,
          skipped_young: 1,
          skipped_identity: 0,
          gone: 0,
          skipped_runs: [],
        } satisfies PurgeReport;
      },
    });

    const wrapper = await mountHistory();
    const button = wrapper.get('[data-action="empty-trash"]');
    expect(button.text()).toBe('Empty Trash…');
    // An ordinary button: the destructive colour is only in the sheet.
    expect(button.attributes('data-variant')).toBe('secondary');
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);

    await button.trigger('click');
    const dialog = wrapper.get('[role="dialog"]');
    expect(dialog.text()).toContain('cannot be undone');
    expect(dialog.get('[data-action="purge-confirm"]').attributes('data-variant')).toBe('danger');
    expect(invoke).not.toHaveBeenCalledWith('purge');

    await dialog.get('[data-action="purge-cancel"]').trigger('click');
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
    expect(invoke).not.toHaveBeenCalledWith('purge');

    await button.trigger('click');
    await wrapper.get('[data-action="purge-confirm"]').trigger('click');
    await flushPromises();

    expect(invoke).toHaveBeenCalledWith('purge');
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
    const toast = wrapper.get('[data-part="toast"]');
    expect(toast.text()).toContain('Permanently removed 3 items (4 MB).');
    expect(toast.text()).toContain('Kept 1 recent item');
    expect(wrapper.findAll('[data-part="status"]')[0]!.text()).toBe('Emptied');
    expect(button.attributes('disabled')).toBeDefined();
  });

  it('renders the empty state with a link to Smart Scan', async () => {
    mockCommands({ runs: () => ({ schema: 'kitx9-sweep/runs@1', runs: [] }) });

    const wrapper = await mountHistory();
    expect(wrapper.text()).toContain('No cleans yet');
    expect(wrapper.get('[data-action="empty-scan-link"]').attributes('href')).toBe('/');
    expect(wrapper.get('[data-part="technical-details"]').attributes('href')).toBe('/advanced/runs');
    expect(wrapper.get('[data-action="empty-trash"]').attributes('disabled')).toBeDefined();
  });

  it('speaks Vietnamese and offers a retry when loading fails', async () => {
    currentLang.value = 'vi';
    let failures = 1;
    mockCommands({
      runs: () => {
        if (failures-- > 0) {
          throw { schema: 'kitx9-sweep/error@3', code: 'internal', exit_code: 1, message: 'Disk read failed' };
        }
        return { schema: 'kitx9-sweep/runs@1', runs: [sampleRuns[0]!] };
      },
    });

    const wrapper = await mountHistory();
    expect(wrapper.get('[role="alert"]').text()).toContain(viHistory.errorTitle);
    await wrapper.get('[role="alert"] button').trigger('click');
    await flushPromises();

    expect(wrapper.get('[data-section="today"] h2').text()).toBe(viHistory.section.today);
    const row = wrapper.get('[data-part="history-row"]');
    expect(row.get('[data-part="moved-size"]').text()).toBe(viHistory.movedToTrash.replace('{size}', '4 MB'));
    expect(row.get('[data-part="approval-label"]').text()).toBe(viHistory.approved.app);
    expect(row.get('[data-part="status"]').text()).toBe(viHistory.status.inTrash);
    expect(wrapper.get('[data-action="empty-trash"]').text()).toBe(viHistory.purge.button);
  });

  it('opens the items of a run with their risk and a "Show in folder" button for where each is now', async () => {
    const planItem = (id: string, name: string, extra: object) => ({
      id,
      path: `/home/u/${name}`,
      risk: 'regenerable',
      category: 'xcode',
      ...extra,
    });
    mockCommands({
      run_detail: ({ runId }) =>
        detailOf(runId!, [
          entry('a', 'app/target'),
          entry('b', 'DerivedData', { kind: 'restored', at: NOW }),
          entry('c', 'dist', { kind: 'purged', at: NOW, freed_bytes: 1 }),
          { item_id: 'd', path: '/home/u/x', outcome: 'skipped', reason: 'held' },
        ]),
      get_plan: () => ({
        items: [
          planItem('a', 'app/target', { category: 'project_build', title: 'Rust project build files' }),
          planItem('b', 'DerivedData', { title: 'Xcode build files', risk: 'redownload' }),
        ],
      }),
      path_exists: ({ path }) => !path!.endsWith('target'),
      reveal_path: () => undefined,
    });

    const wrapper = await mountHistory();
    const first = wrapper.findAll('[data-part="history-row"]')[0]!;
    expect(first.find('[data-part="run-items"]').exists()).toBe(false);
    const toggle = first.get('[data-action="toggle-items"]');
    await toggle.trigger('click');
    await flushPromises();

    expect(toggle.attributes('aria-expanded')).toBe('true');
    expect(invoke).toHaveBeenCalledWith('run_detail', { runId: 'run-2026-03' });
    expect(invoke).toHaveBeenCalledWith('get_plan', { hash: 'c'.repeat(64) });
    const items = first.findAll('[data-part="run-item"]');
    // A project folder is named by its project; the one the plan does not know, by its folder.
    expect(items.map((li) => li.get('[data-part="item-title"]').text())).toEqual([
      'app/target',
      'Xcode build files',
      'dist',
    ]);
    expect(items.map((li) => li.find('[data-part="risk-label"]').exists())).toEqual([true, true, false]);

    // In the Trash: shown there. Restored: shown at the original place. Purged: nothing to show.
    expect(invoke).toHaveBeenCalledWith('path_exists', {
      path: '/home/u/.Trash/app/target',
      runId: 'run-2026-03',
    });
    expect(invoke).toHaveBeenCalledWith('path_exists', {
      path: '/home/u/DerivedData',
      runId: 'run-2026-03',
    });
    const buttons = items.map((li) => li.get('[data-action="reveal"]'));
    expect(buttons[0]!.attributes('aria-label')).toBe('Show app/target in folder');
    // `target` is gone and `dist` has no path: both are off; the restored one is on.
    expect(buttons[0]!.attributes('disabled')).toBeDefined();
    expect(buttons[1]!.attributes('disabled')).toBeUndefined();
    expect(buttons[2]!.attributes('disabled')).toBeDefined();

    await buttons[1]!.trigger('click');
    expect(invoke).toHaveBeenCalledWith('reveal_path', {
      path: '/home/u/DerivedData',
      runId: 'run-2026-03',
    });

    await toggle.trigger('click');
    expect(first.find('[data-part="run-items"]').exists()).toBe(false);
  });

  it('still lists the items when the plan of a run is gone', async () => {
    mockCommands({
      run_detail: ({ runId }) => detailOf(runId!, [entry('a', 'target')]),
    });
    const wrapper = await mountHistory();
    const first = wrapper.findAll('[data-part="history-row"]')[0]!;
    await first.get('[data-action="toggle-items"]').trigger('click');
    await flushPromises();
    expect(first.get('[data-part="item-title"]').text()).toBe('target');
    expect(first.find('[data-part="risk-label"]').exists()).toBe(false);
  });
});

describe('daySection', () => {
  it('cuts at local midnight, not 24 hours back', () => {
    const now = new Date(2026, 11, 8, 0, 30).getTime();
    expect(daySection(new Date(2026, 11, 8, 0, 0).getTime(), now)).toBe('today');
    expect(daySection(new Date(2026, 11, 7, 23, 59).getTime(), now)).toBe('yesterday');
    expect(daySection(new Date(2026, 11, 7, 0, 0).getTime(), now)).toBe('yesterday');
    expect(daySection(new Date(2026, 11, 6, 23, 59).getTime(), now)).toBe('earlier');
  });
});
