import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
}));

import { invoke } from '@tauri-apps/api/core';
import type { CleanResult } from '../../api/consumer';
import type { PurgeReport, UndoReport } from '../../api/runs';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { currentLang } from '../../i18n';
import viCatalog from '../../i18n/vi.json';
import CleanedView from './CleanedView.vue';
import { formatDecimalBytes, humanizeSkippedTitle } from './format';

const MB = 1_000_000;
const GB = 1_000_000_000;

function makeResult(overrides: Partial<CleanResult> = {}): CleanResult {
  return {
    run_id: 'run-2026-42',
    moved_bytes: 883 * MB,
    item_count: 3,
    skipped: [],
    free_before: 65.5 * GB,
    free_after: 66.4 * GB,
    ...overrides,
  };
}

async function mountView() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', name: 'home', component: { template: '<div>home</div>' } },
      { path: '/cleaned', name: 'cleaned', component: CleanedView },
    ],
  });
  await router.push('/cleaned');
  await router.isReady();
  const wrapper = mount(CleanedView, {
    global: { plugins: [router] },
  });
  await flushPromises();
  return { wrapper, router };
}

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  currentLang.value = 'en';
  const flow = useCleanFlow();
  flow.reset();
  flow.setDisk(null);
});

describe('CleanedView', () => {
  it('redirects to / when no result is in flow state', async () => {
    const { wrapper, router } = await mountView();
    expect(router.currentRoute.value.path).toBe('/');
    expect(wrapper.find('[data-view="cleaned"]').exists()).toBe(false);
    wrapper.unmount();
  });

  it('renders sizes with ~ and "moved to Trash" wording, never "freed"', async () => {
    const flow = useCleanFlow();
    flow.setDisk({ total_bytes: 530.9 * GB, free_bytes: 65.5 * GB, mount: '/' });
    flow.setResult(makeResult({ moved_bytes: 1.5 * GB, free_before: 65.5 * GB, free_after: 65.5 * GB }));

    const { wrapper } = await mountView();

    const text = wrapper.text();
    expect(wrapper.get('[data-part="headline"]').text()).toBe('~1.5 GB moved to Trash');
    expect(text).not.toMatch(/freed/i);
    expect(wrapper.get('[data-part="free-transition"]').text()).toBe('65.5 GB → 67.0 GB');
    expect(wrapper.get('[data-part="space-free-now"]').text()).toContain('Free space now 65.5 GB');
    expect(wrapper.get('[data-part="space-in-trash"]').text()).toContain('In Trash ~1.5 GB');
    expect(wrapper.get('[data-part="space-free-after"]').text()).toContain(
      'Free after emptying Trash 67.0 GB',
    );
    expect(wrapper.get('[data-part="space-used"]').text()).toContain('Used 463.9 GB');
    expect(wrapper.find('[data-part="disk-bar"]').exists()).toBe(true);
    expect(wrapper.find('[data-part="skipped"]').exists()).toBe(false);
    wrapper.unmount();
  });

  it('renders Vietnamese catalog strings when currentLang is vi', async () => {
    currentLang.value = 'vi';
    const flow = useCleanFlow();
    flow.setResult(makeResult());

    const { wrapper } = await mountView();
    expect(wrapper.get('[data-part="headline"]').text()).toBe(
      viCatalog.cleaned.headline.replace('{size}', '883 MB'),
    );
    expect(wrapper.get('[data-action="undo"]').text()).toContain(viCatalog.cleaned.actions.undo);
    expect(wrapper.get('[data-action="empty-trash"]').text()).toContain(
      viCatalog.cleaned.actions.emptyTrash,
    );
    expect(wrapper.get('[data-action="done"]').text()).toContain(viCatalog.cleaned.actions.done);
    wrapper.unmount();
  });

  it('lists skipped items briefly when any were skipped', async () => {
    const flow = useCleanFlow();
    flow.setResult(
      makeResult({
        skipped: [
          { id: 'xcode_derived', title: 'Xcode build files', reason: 'In use by Xcode' },
          { id: 'npm_cache', title: '', reason: 'No longer exists' },
        ],
      }),
    );

    const { wrapper } = await mountView();
    const skipped = wrapper.get('[data-part="skipped"]');
    expect(skipped.text()).toContain('Skipped 2 items');
    const items = skipped.findAll('[data-part="skipped-item"]');
    expect(items).toHaveLength(2);
    expect(items[0]!.text()).toContain('Xcode build files');
    expect(items[0]!.text()).toContain('In use by Xcode');
    expect(items[1]!.text()).toContain('Npm cache');
    expect(items[1]!.text()).toContain('No longer exists');
    wrapper.unmount();
  });

  it('calls undo with run_id, shows restored result, and returns to / on Done', async () => {
    const flow = useCleanFlow();
    flow.setPhase('cleaned');
    flow.setResult(makeResult({ run_id: 'run-undo-99' }));

    const report: UndoReport = {
      schema: 'kitx9-sweep/undo@1',
      run_id: 'run-undo-99',
      status: 'undone',
      restored_count: 3,
      gone_count: 1,
      not_undoable_count: 0,
      skipped_count: 0,
      failed_count: 0,
      entries: [],
    };
    vi.mocked(invoke).mockResolvedValueOnce(report);

    const { wrapper, router } = await mountView();
    await wrapper.get('[data-action="undo"]').trigger('click');
    await flushPromises();

    expect(invoke).toHaveBeenCalledWith('undo', { runId: 'run-undo-99' });
    const undoView = wrapper.get('[data-part="undo-result"]');
    expect(undoView.text()).toContain('Files restored');
    expect(undoView.text()).toContain('Restored 3 items back to their original location.');
    expect(undoView.text()).toContain('1 item was already gone from Trash.');

    await wrapper.get('[data-action="done"]').trigger('click');
    await flushPromises();
    expect(flow.state.result).toBeNull();
    expect(flow.state.phase).toBe('idle');
    expect(router.currentRoute.value.path).toBe('/');
    wrapper.unmount();
  });

  it('requires inline confirmation before calling purge for Empty Trash', async () => {
    const flow = useCleanFlow();
    flow.setResult(makeResult());

    const purgeReport: PurgeReport = {
      schema: 'kitx9-sweep/purge@2',
      purged_items: 2,
      freed_bytes: 500 * MB,
      skipped_young: 1,
      skipped_identity: 0,
      gone: 0,
      skipped_runs: [],
    };
    vi.mocked(invoke).mockResolvedValueOnce(purgeReport);

    const { wrapper } = await mountView();

    // First click reveals inline confirmation without calling purge.
    await wrapper.get('[data-action="empty-trash"]').trigger('click');
    expect(invoke).not.toHaveBeenCalled();

    const confirmPanel = wrapper.get('[data-part="empty-confirm"]');
    expect(confirmPanel.text()).toContain('cannot be undone');

    // Cancel closes the confirmation without calling purge.
    await wrapper.get('[data-action="cancel-empty"]').trigger('click');
    expect(wrapper.find('[data-part="empty-confirm"]').exists()).toBe(false);
    expect(invoke).not.toHaveBeenCalled();

    // Open again and confirm permanently emptying Trash.
    await wrapper.get('[data-action="empty-trash"]').trigger('click');
    await wrapper.get('[data-action="confirm-empty"]').trigger('click');
    await flushPromises();

    expect(invoke).toHaveBeenCalledWith('purge');
    expect(wrapper.find('[data-part="empty-confirm"]').exists()).toBe(false);
    const notice = wrapper.get('[data-part="purge-result"]');
    expect(notice.text()).toContain('Permanently removed 2 items (500 MB).');
    expect(notice.text()).toContain('1 recent item stayed in Trash during the 72-hour safety window.');
    wrapper.unmount();
  });

  it('shows an inline error alert when undo or purge fails', async () => {
    const flow = useCleanFlow();
    flow.setResult(makeResult({ run_id: 'run-fail-1' }));

    vi.mocked(invoke).mockRejectedValueOnce({
      schema: 'kitx9-sweep/error@3',
      code: 'io',
      exit_code: 1,
      message: 'Trash folder unavailable',
    });

    const { wrapper } = await mountView();
    await wrapper.get('[data-action="undo"]').trigger('click');
    await flushPromises();

    expect(wrapper.get('[data-part="error"]').text()).toContain('Trash folder unavailable (io)');
    wrapper.unmount();
  });

  it('resets flow state and navigates to / when Done is clicked', async () => {
    const flow = useCleanFlow();
    flow.setPhase('cleaned');
    flow.setResult(makeResult());

    const { wrapper, router } = await mountView();
    await wrapper.get('[data-action="done"]').trigger('click');
    await flushPromises();

    expect(flow.state.result).toBeNull();
    expect(flow.state.phase).toBe('idle');
    expect(flow.state.items).toEqual([]);
    expect(router.currentRoute.value.path).toBe('/');
    wrapper.unmount();
  });
});

describe('cleaned format helpers', () => {
  it('formats decimal sizes like Finder', () => {
    expect(formatDecimalBytes(0)).toBe('0 B');
    expect(formatDecimalBytes(512)).toBe('512 B');
    expect(formatDecimalBytes(1_500)).toBe('1.5 KB');
    expect(formatDecimalBytes(883 * MB)).toBe('883 MB');
    expect(formatDecimalBytes(65.5 * GB)).toBe('65.5 GB');
    expect(formatDecimalBytes(464.5 * GB)).toBe('464.5 GB');
  });

  it('humanizes fallback skipped titles without showing raw rule ids', () => {
    expect(humanizeSkippedTitle('Xcode build files', 'xcode.derived_data')).toBe('Xcode build files');
    expect(humanizeSkippedTitle('', 'xcode.derived_data')).toBe('Xcode derived data');
    expect(humanizeSkippedTitle(undefined, 'rust-cargo-cache')).toBe('Rust cargo cache');
  });
});
