import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: class {},
}));

import { invoke } from '@tauri-apps/api/core';
import type { CleanResult, ConsumerItem } from '../../api/consumer';
import type { PurgeReport, UndoReport } from '../../api/runs';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { currentLang } from '../../i18n';
import viCatalog from '../../i18n/vi.json';
import CleanedView from './CleanedView.vue';
import { humanizeSkippedTitle } from './wording';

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

async function mountView(attachTo?: HTMLElement) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', name: 'home', component: { template: '<div>home</div>' } },
      { path: '/cleaned', name: 'cleaned', component: CleanedView },
      { path: '/results', name: 'results', component: { template: '<div>results</div>' } },
    ],
  });
  await router.push('/cleaned');
  await router.isReady();
  const wrapper = mount(CleanedView, {
    attachTo,
    global: { plugins: [router] },
  });
  await flushPromises();
  return { wrapper, router };
}

const moved = (id: string, title: string) =>
  ({
    id,
    title,
    category: 'xcode',
    bytes_reclaimable: 500 * MB,
    estimate: true,
    plannable: true,
    selected: true,
    risk: 'regenerable',
  }) as unknown as ConsumerItem;

/** A real clean of `items`, so the flow knows which of them went to the Trash. */
async function runClean(items: ConsumerItem[], result: CleanResult): Promise<void> {
  const flow = useCleanFlow();
  flow.setItems(items);
  vi.mocked(invoke).mockResolvedValueOnce(result);
  await flow.cleanSelectedItems(false);
}

afterEach(() => {
  vi.unstubAllGlobals();
});

beforeEach(() => {
  // Reduced motion, so sizes show at once; the count-up has its own test.
  vi.stubGlobal('matchMedia', () => ({ matches: true }));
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
    expect(wrapper.get('[data-part="free-transition"]').text()).toBe(
      '65.5 GB → 67 GB available after you empty the Trash',
    );
    expect(wrapper.get('[data-part="space-free-now"]').text()).toContain('Available 65.5 GB');
    expect(wrapper.get('[data-part="space-in-trash"]').text()).toContain('In Trash ~1.5 GB');
    expect(wrapper.get('[data-part="space-used"]').text()).toContain('Used 464 GB');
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

  it('calls undo with run_id and goes back to Results with the items on the list again', async () => {
    const flow = useCleanFlow();
    await runClean([moved('a', 'Build files'), moved('b', 'Old logs')], makeResult({ run_id: 'run-undo-99' }));

    const report: UndoReport = {
      schema: 'kitx9-sweep/undo@1',
      run_id: 'run-undo-99',
      status: 'completed',
      restored_count: 2,
      gone_count: 0,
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
    expect(router.currentRoute.value.path).toBe('/results');
    expect(flow.state.phase).toBe('results');
    expect(flow.state.items.map((i) => i.id)).toEqual(['a', 'b']);
    expect([...flow.state.departed]).toEqual([]);
    expect([...flow.state.returned]).toEqual(['a', 'b']);
    expect(flow.selectedItems.value).toHaveLength(2);
    // The toast of the next screen says what happened.
    expect(flow.state.undoNotice).toEqual(report);
    expect(flow.state.undoOffer).toBeNull();
    wrapper.unmount();
  });

  it('keeps off the list what an Undo could not put back', async () => {
    const flow = useCleanFlow();
    await runClean([moved('a', 'Build files'), moved('b', 'Old logs')], makeResult());
    vi.mocked(invoke).mockResolvedValueOnce({
      restored_count: 1,
      gone_count: 1,
      not_undoable_count: 0,
      skipped_count: 0,
      failed_count: 0,
      entries: [
        { item_id: 'a', path: '/a', outcome: 'restored' },
        { item_id: 'b', path: '/b', outcome: 'gone' },
      ],
    });

    const { wrapper } = await mountView();
    await wrapper.get('[data-action="undo"]').trigger('click');
    await flushPromises();

    expect(flow.state.items.map((i) => i.id)).toEqual(['a']);
    wrapper.unmount();
  });

  it('requires a confirmation sheet before calling purge for Empty Trash', async () => {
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

    // First click opens the sheet without calling purge.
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

describe('CleanedView actions and motion', () => {
  it('makes Done the default button', async () => {
    useCleanFlow().setResult(makeResult());
    const { wrapper } = await mountView(document.body);
    const done = wrapper.get('[data-action="done"]');
    expect(done.attributes('data-variant')).toBe('primary');
    expect(document.activeElement).toBe(done.element);
    expect(wrapper.get('[data-action="undo"]').attributes('data-variant')).toBe('secondary');
    wrapper.unmount();
  });

  it('keeps Undo on offer for other screens after Done', async () => {
    const flow = useCleanFlow();
    flow.setResult(makeResult({ run_id: 'run-later' }));
    const { wrapper } = await mountView();
    await wrapper.get('[data-action="done"]').trigger('click');
    await flushPromises();
    expect(flow.state.result).toBeNull();
    expect(flow.state.undoOffer?.run_id).toBe('run-later');
    wrapper.unmount();
  });

  it('undoes with Command-Z while the screen is open, and not after it closes', async () => {
    useCleanFlow().setResult(makeResult({ run_id: 'run-keys' }));
    vi.mocked(invoke).mockRejectedValue({ code: 'io', message: 'No access' });
    const { wrapper } = await mountView();
    const press = () => window.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', metaKey: true }));

    press();
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('undo', { runId: 'run-keys' });

    wrapper.unmount();
    press();
    expect(invoke).toHaveBeenCalledTimes(1);
  });

  it('lists what moved when the count is opened, without the skipped items', async () => {
    await runClean(
      [moved('a', 'Build files'), moved('b', 'Old logs')],
      makeResult({ item_count: 1, skipped: [{ id: 'b', title: 'Old logs', reason: 'In use' }] }),
    );

    const { wrapper } = await mountView();
    expect(wrapper.find('[data-part="moved-items"]').exists()).toBe(false);
    await wrapper.get('[data-part="item-count"]').trigger('click');
    const list = wrapper.get('[data-part="moved-items"]');
    expect(list.findAll('li')).toHaveLength(1);
    expect(list.text()).toContain('Build files');
    expect(list.text()).toContain('~500 MB');
    wrapper.unmount();
  });

  it('counts the size up, and shows it at once under reduced motion', async () => {
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => frames.push(cb));
    vi.stubGlobal('cancelAnimationFrame', () => {});
    let reduced = false;
    vi.stubGlobal('matchMedia', () => ({ matches: reduced }));
    useCleanFlow().setResult(makeResult({ moved_bytes: 800 * MB }));

    const { wrapper } = await mountView();
    const headline = () => wrapper.get('[data-part="headline"]');
    expect(headline().text()).toBe('~0 B moved to Trash');
    // Screen readers hear the final size, not the count.
    expect(headline().attributes('aria-label')).toBe('~800 MB moved to Trash');
    frames.shift()!(performance.now() + 900);
    await flushPromises();
    expect(headline().text()).toBe('~800 MB moved to Trash');
    expect(frames).toHaveLength(0);
    wrapper.unmount();

    reduced = true;
    const still = await mountView();
    expect(still.wrapper.get('[data-part="headline"]').text()).toBe('~800 MB moved to Trash');
    expect(frames).toHaveLength(0);
    still.wrapper.unmount();
  });
});

describe('cleaned wording', () => {
  it('humanizes fallback skipped titles without showing raw rule ids', () => {
    expect(humanizeSkippedTitle('Xcode build files', 'xcode.derived_data')).toBe('Xcode build files');
    expect(humanizeSkippedTitle('', 'xcode.derived_data')).toBe('Xcode derived data');
    expect(humanizeSkippedTitle(undefined, 'rust-cargo-cache')).toBe('Rust cargo cache');
  });
});
