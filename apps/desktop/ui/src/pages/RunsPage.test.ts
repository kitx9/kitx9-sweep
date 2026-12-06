import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { PurgeReport, RunDetail, RunSummary, UndoReport } from '../api/runs';

vi.mock('../api/runs', () => ({
  listRuns: vi.fn(),
  getRunDetail: vi.fn(),
  undoRun: vi.fn(),
  purgeTrash: vi.fn(),
}));

import { getRunDetail, listRuns, purgeTrash, undoRun } from '../api/runs';
import RunsPage from './RunsPage.vue';

const sampleRuns: RunSummary[] = [
  {
    id: 'run-2026-02',
    started_at: 1_796_518_800_000,
    finished_at: 1_796_518_805_000,
    plan_hash: 'b'.repeat(64),
    approved_by: 'gui',
    items: 2,
    freed: 4096,
    pending_trash: 2048,
    status: 'completed',
    undone: false,
  },
  {
    id: 'run-2026-01',
    started_at: 1_796_515_200_000,
    finished_at: 1_796_515_201_000,
    plan_hash: 'a'.repeat(64),
    approved_by: 'tty',
    items: 1,
    freed: 0,
    pending_trash: 0,
    status: 'undone',
    undone: true,
  },
];

const sampleDetail: RunDetail = {
  schema: 'kitx9-sweep/run-detail@1',
  ...sampleRuns[0]!,
  entries: [
    {
      item_id: 'item-1',
      path: '/home/u/.cache/go-build',
      outcome: 'trashed',
      ticket: {
        original_path: '/home/u/.cache/go-build',
        trash_path: '/home/u/.Trash/go-build',
        trashed_at: 1_796_518_801_000,
        bytes_reclaimable: 2048,
      },
    },
    {
      item_id: 'item-2',
      path: '/home/u/go/pkg/mod',
      outcome: 'native_command_ran',
      exit_status: 0,
    },
  ],
};

beforeEach(() => {
  vi.mocked(listRuns).mockReset();
  vi.mocked(getRunDetail).mockReset();
  vi.mocked(undoRun).mockReset();
  vi.mocked(purgeTrash).mockReset();
});

describe('RunsPage', () => {
  it('marks runs approved by the policy with an auto badge and says so in the detail', async () => {
    const auto: RunSummary = { ...sampleRuns[0]!, id: 'run-auto', approved_by: 'policy' };
    vi.mocked(listRuns).mockResolvedValue([auto, sampleRuns[1]!]);
    vi.mocked(getRunDetail).mockResolvedValue({ ...sampleDetail, ...auto });
    const wrapper = mount(RunsPage);
    await flushPromises();
    const rows = wrapper.findAll('tbody tr');
    expect(rows[0]!.find('[data-testid="auto-badge"]').text()).toBe('auto');
    expect(rows[1]!.find('[data-testid="auto-badge"]').exists()).toBe(false);

    await rows[0]!.trigger('click');
    await flushPromises();
    expect(wrapper.get('aside').text()).toContain('Approved by policy');
  });

  it('opens the details in an inspector beside the table without hiding any column', async () => {
    vi.mocked(listRuns).mockResolvedValue(sampleRuns);
    vi.mocked(getRunDetail).mockResolvedValue(sampleDetail);
    const wrapper = mount(RunsPage);
    await flushPromises();
    const headers = wrapper.findAll('thead th').length;

    await wrapper.findAll('tbody tr')[0]!.trigger('click');
    await flushPromises();
    expect(wrapper.find('aside').exists()).toBe(true);
    expect(wrapper.text()).toContain('b'.repeat(64));
    expect(wrapper.text()).toContain('gui');
    expect(wrapper.findAll('thead th')).toHaveLength(headers);
    expect(wrapper.findAll('thead th').every((th) => !th.classes().includes('hidden'))).toBe(true);

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    expect(wrapper.find('aside').exists()).toBe(false);
  });

  it('shows the pending-in-trash total and how many runs can still be undone', async () => {
    vi.mocked(listRuns).mockResolvedValue(sampleRuns);
    const wrapper = mount(RunsPage);
    await flushPromises();
    const strip = wrapper.find('[data-testid="runs-summary"]');
    expect(strip.text()).toContain('2.0 KiB');
    expect(strip.text()).toContain('1');
    expect(strip.text()).toContain('of 2 runs');
  });

  it('lists runs newest first and disables Undo for undone runs', async () => {
    vi.mocked(listRuns).mockResolvedValue(sampleRuns);

    const wrapper = mount(RunsPage);
    await flushPromises();

    const rows = wrapper.findAll('tbody tr');
    expect(rows).toHaveLength(2);
    expect(rows[0]?.text()).toContain('run-2026-02');
    expect(rows[0]?.text()).toContain('Completed');
    expect(rows[0]?.text()).toContain('4.0 KiB');
    expect(rows[0]?.text()).toContain('2.0 KiB');

    expect(rows[1]?.text()).toContain('run-2026-01');
    expect(rows[1]?.text()).toContain('Undone');

    const undoButtons = wrapper
      .findAll('tbody button')
      .filter((b) => b.text() === 'Undo');
    expect(undoButtons).toHaveLength(2);
    expect((undoButtons[0]?.element as HTMLButtonElement).disabled).toBe(false);
    expect((undoButtons[1]?.element as HTMLButtonElement).disabled).toBe(true);
  });

  it('loads and displays per-item run details when a run is selected', async () => {
    vi.mocked(listRuns).mockResolvedValue(sampleRuns);
    vi.mocked(getRunDetail).mockResolvedValue(sampleDetail);

    const wrapper = mount(RunsPage);
    await flushPromises();

    const detailsButtons = wrapper
      .findAll('tbody button')
      .filter((b) => b.text() === 'Details');
    await detailsButtons[0]?.trigger('click');
    await flushPromises();

    expect(getRunDetail).toHaveBeenCalledWith('run-2026-02');
    expect(wrapper.text()).toContain('Run details');
    expect(wrapper.text()).toContain('/home/u/.cache/go-build');
    expect(wrapper.text()).toContain('Trashed (2.0 KiB)');
    expect(wrapper.text()).toContain('/home/u/go/pkg/mod');
    expect(wrapper.text()).toContain('Native command (exit 0)');
  });

  it('shows the per-entry state of a trashed item', async () => {
    vi.mocked(listRuns).mockResolvedValue(sampleRuns);
    const restored = structuredClone(sampleDetail);
    const first = restored.entries[0]!;
    if (first.outcome === 'trashed') {
      first.ticket.state = { kind: 'restored', at: 1_796_518_900_000 };
    }
    vi.mocked(getRunDetail).mockResolvedValue(restored);
    const wrapper = mount(RunsPage);
    await flushPromises();
    await wrapper.findAll('tbody tr')[0]!.trigger('click');
    await flushPromises();
    expect(wrapper.find('aside').text()).toContain('Restored');
    expect(wrapper.find('aside').text()).not.toContain('Trashed (2.0 KiB)');
  });

  it('requires confirm dialog for undo, shows results, and reloads runs', async () => {
    const updatedRuns: RunSummary[] = [
      { ...sampleRuns[0]!, pending_trash: 0, status: 'partial', undone: false },
      sampleRuns[1]!,
    ];
    vi.mocked(listRuns)
      .mockResolvedValueOnce(sampleRuns)
      .mockResolvedValueOnce(updatedRuns);

    const undoReport: UndoReport = {
      schema: 'kitx9-sweep/undo@1',
      run_id: 'run-2026-02',
      status: 'partial',
      restored_count: 1,
      gone_count: 0,
      not_undoable_count: 1,
      skipped_count: 0,
      failed_count: 0,
      entries: [
        { item_id: 'item-1', path: '/home/u/.cache/go-build', outcome: 'restored' },
        { item_id: 'item-2', path: '/home/u/go/pkg/mod', outcome: 'not_undoable' },
      ],
    };
    vi.mocked(undoRun).mockResolvedValue(undoReport);

    const wrapper = mount(RunsPage);
    await flushPromises();

    const undoBtn = wrapper
      .findAll('tbody button')
      .find((b) => b.text() === 'Undo' && !(b.element as HTMLButtonElement).disabled);
    await undoBtn?.trigger('click');

    // Confirm dialog is open, undoRun has not been called yet.
    const dialog = wrapper.find('[role="dialog"]');
    expect(dialog.exists()).toBe(true);
    expect(dialog.text()).toContain('run-2026-02');
    expect(undoRun).not.toHaveBeenCalled();

    // Confirm undo.
    const confirmBtn = dialog
      .findAll('button')
      .find((b) => b.text() === 'Undo run');
    await confirmBtn?.trigger('click');
    await flushPromises();

    expect(undoRun).toHaveBeenCalledWith('run-2026-02');
    expect(listRuns).toHaveBeenCalledTimes(2);
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
    expect(wrapper.text()).toContain('Undo result for run-2026-02');
    expect(wrapper.text()).toContain('Restored: 1');
    expect(wrapper.text()).toContain('Gone: 0');
    expect(wrapper.text()).toContain('Not undoable: 1');
    expect(wrapper.text()).toContain('Failed: 0');
  });

  it('requires typing purge to confirm purge and never purges without it', async () => {
    vi.mocked(listRuns).mockResolvedValue(sampleRuns);
    const purgeReport: PurgeReport = {
      schema: 'kitx9-sweep/purge@2',
      purged_items: 1,
      freed_bytes: 2048,
      skipped_young: 1,
      skipped_identity: 0,
      gone: 0,
      skipped_runs: [],
    };
    vi.mocked(purgeTrash).mockResolvedValue(purgeReport);

    const wrapper = mount(RunsPage);
    await flushPromises();

    const openPurgeBtn = wrapper
      .findAll('button')
      .find((b) => b.text() === 'Purge trash');
    await openPurgeBtn?.trigger('click');

    const dialog = wrapper.find('[role="dialog"]');
    expect(dialog.exists()).toBe(true);
    expect(dialog.text()).toContain('72 hours');

    const input = dialog.find('#purge-confirm-input');
    const confirmBtn = dialog.findAll('button').find((b) => b.text() === 'Purge');
    expect((confirmBtn?.element as HTMLButtonElement).disabled).toBe(true);

    // Partial or wrong-case text must keep confirm disabled and never invoke purge.
    await input.setValue('purg');
    expect((confirmBtn?.element as HTMLButtonElement).disabled).toBe(true);
    await input.trigger('keydown.enter');
    expect(purgeTrash).not.toHaveBeenCalled();

    await input.setValue('PURGE');
    expect((confirmBtn?.element as HTMLButtonElement).disabled).toBe(true);
    await confirmBtn?.trigger('click');
    expect(purgeTrash).not.toHaveBeenCalled();

    // Exact "purge" enables confirm and invokes purgeTrash.
    await input.setValue('purge');
    expect((confirmBtn?.element as HTMLButtonElement).disabled).toBe(false);
    await confirmBtn?.trigger('click');
    await flushPromises();

    expect(purgeTrash).toHaveBeenCalledWith();
    expect(listRuns).toHaveBeenCalledTimes(2);
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
    expect(wrapper.text()).toContain('Purged 1 item and freed 2.0 KiB.');
    expect(wrapper.text()).toContain('Skipped 1 item');
  });

  it('renders empty and error states', async () => {
    vi.mocked(listRuns).mockResolvedValueOnce([]);
    const emptyWrapper = mount(RunsPage);
    await flushPromises();
    expect(emptyWrapper.text()).toContain('No cleanup runs recorded yet.');

    vi.mocked(listRuns).mockRejectedValueOnce({
      schema: 'kitx9-sweep/error@3',
      code: 'internal',
      exit_code: 1,
      message: 'State directory unreadable',
    });
    const errWrapper = mount(RunsPage);
    await flushPromises();
    expect(errWrapper.text()).toContain('Failed to load runs');
    expect(errWrapper.text()).toContain('State directory unreadable (internal)');
  });
});
