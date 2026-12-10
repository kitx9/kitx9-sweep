import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { ItemView, ScanView } from '../../api/types.gen';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { currentLang } from '../../i18n';
import ScanningView from './ScanningView.vue';

/** Stands in for the Tauri channel that `scanStream` reports progress on. */
const { invoke, Channel } = vi.hoisted(() => {
  class Channel {
    onmessage: ((progress: unknown) => void) | null = null;
  }
  return { invoke: vi.fn(), Channel };
});

vi.mock('@tauri-apps/api/core', () => ({ invoke, Channel }));

const item: ItemView = {
  schema: 'kitx9-sweep/item@3',
  id: 'xcode-1',
  path: '/Users/u/Library/Developer/Xcode/DerivedData',
  category: 'xcode',
  risk: 'regenerable',
  bytes_logical: 626_000_000,
  bytes_reclaimable: 626_000_000,
  estimate: true,
  reason: 'Xcode build files',
  cost: 'Rebuilds the next time you build',
  rule: 'xcode.derived-data',
  held_by: [],
  selected: true,
  plannable: true,
};

const scanView: ScanView = {
  schema: 'kitx9-sweep/scan@3',
  totals: {
    items: 1,
    bytes_logical: item.bytes_logical,
    bytes_reclaimable: item.bytes_reclaimable,
    estimate: true,
  },
  items: [item],
};

const emptyScan: ScanView = {
  schema: 'kitx9-sweep/scan@3',
  totals: { items: 0, bytes_logical: 0, bytes_reclaimable: 0, estimate: false },
  items: [],
};

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

let wrapper: VueWrapper | undefined;

/** Mounts the view on `/scanning` and hands back the channel of the scan it started. */
async function mountScanning() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: ['/', '/scanning', '/results'].map((path) => ({ path, component: ScanningView })),
  });
  await router.push('/scanning');
  await router.isReady();
  const push = vi.spyOn(router, 'push');
  wrapper = mount(ScanningView, { global: { plugins: [router] } });
  const args = vi.mocked(invoke).mock.calls.at(-1)?.[1] as { onProgress: InstanceType<typeof Channel> };
  return { wrapper, push, channel: args.onProgress };
}

function report(
  channel: InstanceType<typeof Channel>,
  done: number,
  total: number,
  currentLabel: string,
  foundBytes: number,
): void {
  channel.onmessage?.({ done, total, current_label: currentLabel, found_bytes: foundBytes });
}

/** The list's rows as `[category, state, status]`. */
function rows(view: VueWrapper) {
  return view.findAll('[data-part="categories"] li').map((row) => {
    const status = row.get('[data-part="category-status"]');
    const spoken = status.find('.sr-only');
    const all = status.text();
    return [
      row.attributes('data-category'),
      row.attributes('data-state'),
      (spoken.exists() ? all.slice(spoken.text().length) : all).trim(),
    ];
  });
}

const text = (view: VueWrapper, part: string) => view.get(`[data-part="${part}"]`).text();
const percent = (view: VueWrapper) => view.get('[role="progressbar"]').attributes('aria-valuenow');
const found = (view: VueWrapper) => text(view, 'orb-found');

/** The finished ring stays a moment before the results open. */
async function opened(push: unknown): Promise<void> {
  await vi.advanceTimersByTimeAsync(700);
  expect(push).toHaveBeenCalledWith('/results');
}

/** Reduced motion shows every number at once; the count-up has its own test. */
function stubMotion(reduce: boolean): void {
  vi.stubGlobal('matchMedia', () => ({ matches: reduce }));
}

beforeEach(() => {
  // The clock is the test's: count-ups and holds never depend on how busy the machine is.
  vi.useFakeTimers({
    toFake: ['setTimeout', 'clearTimeout', 'requestAnimationFrame', 'cancelAnimationFrame', 'performance'],
  });
  stubMotion(true);
  vi.mocked(invoke).mockImplementation(() => deferred<ScanView>().promise);
});

afterEach(() => {
  wrapper?.unmount();
  wrapper = undefined;
  useCleanFlow().reset();
  currentLang.value = 'en';
  vi.mocked(invoke).mockReset();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe('ScanningView', () => {
  it('starts one scan on mount and moves the ring, the percent and the found size', async () => {
    const { wrapper: view, channel } = await mountScanning();
    const flow = useCleanFlow();

    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke.mock.calls[0][0]).toBe('scan_stream');
    expect(flow.state.phase).toBe('scanning');
    expect(percent(view)).toBe('0');
    expect(text(view, 'status')).toBe('Scanning…');

    report(channel, 3, 12, 'Xcode', 626_000_000);
    await flushPromises();

    expect(text(view, 'orb-caption')).toBe('25% · found');
    expect(found(view)).toBe('~626 MB');
    expect(view.get('[role="progressbar"]').attributes()).toMatchObject({
      'aria-valuenow': '25',
      'aria-valuetext': '25 percent done, ~626 MB found so far',
    });
    expect(text(view, 'status')).toBe('Scanning Xcode…');
    expect(flow.state.progress).toMatchObject({ done: 3, total: 12, found_bytes: 626_000_000 });

    report(channel, 11, 12, 'Xcode', 1_043_000_000);
    await flushPromises();

    // Never 100 % before the last location.
    expect(percent(view)).toBe('91');
    expect(found(view)).toBe('~1.04 GB');
  });

  /** One update that names every place to come, as the engine's first one does. */
  const announce = (channel: InstanceType<typeof Channel>) =>
    channel.onmessage?.({
      done: 1,
      total: 6,
      current_label: 'Xcode',
      places: [
        { label: 'Xcode', category: 'xcode' },
        { label: 'npm', category: 'node' },
        { label: 'Cargo', category: 'rust' },
        { label: 'Project builds', root: '/Users/u/Developer', category: 'project_build' },
        { label: 'Logs', category: 'logs' },
      ],
      found_bytes: 626_000_000,
    });

  it('shows the rows Smart Scan lists and ticks each one once all its places are done', async () => {
    const { wrapper: view, channel } = await mountScanning();
    expect(rows(view)).toEqual([
      ['caches', 'waiting', 'Waiting'],
      ['builds', 'waiting', 'Waiting'],
      ['projects', 'waiting', 'Waiting'],
      ['logs', 'waiting', 'Waiting'],
    ]);

    announce(channel);
    await flushPromises();
    expect(rows(view)).toEqual([
      ['caches', 'waiting', 'Waiting'],
      ['builds', 'scanning', 'Scanning…'],
      ['projects', 'waiting', 'Waiting'],
      ['logs', 'waiting', 'Waiting'],
    ]);

    report(channel, 2, 6, 'npm', 811_000_000);
    await flushPromises();
    // Half of the caches are still to come.
    report(channel, 3, 6, 'Logs', 811_000_000);
    await flushPromises();
    expect(rows(view)).toEqual([
      ['caches', 'scanning', 'Scanning…'],
      ['builds', 'done', '~626 MB'],
      ['projects', 'waiting', 'Waiting'],
      ['logs', 'scanning', 'Scanning…'],
    ]);

    report(channel, 4, 6, 'Cargo', 900_000_000);
    await flushPromises();
    // Several workers scan at once, so an earlier place can be reported again.
    report(channel, 5, 6, 'Xcode', 950_000_000);
    await flushPromises();
    expect(rows(view)).toEqual([
      ['caches', 'scanning', 'Scanning…'],
      ['builds', 'done', '~676 MB'],
      ['projects', 'waiting', 'Waiting'],
      ['logs', 'done', 'Nothing here'],
    ]);
    expect(text(view, 'status')).toBe('Scanning Cargo…');
  });

  it('names the project folder being read', async () => {
    const { wrapper: view, channel } = await mountScanning();
    announce(channel);
    channel.onmessage?.({
      done: 2,
      total: 6,
      current_label: 'Project builds',
      current_root: '/Users/u/Developer',
      found_bytes: 900_000_000,
    });
    await flushPromises();

    expect(text(view, 'status')).toBe('Looking in /Users/u/Developer…');
    expect(rows(view)[2]).toEqual(['projects', 'scanning', 'Scanning…']);
  });

  it('ticks a row at once when the scan has no place to check for it', async () => {
    const { wrapper: view, channel } = await mountScanning();
    channel.onmessage?.({
      done: 1,
      total: 2,
      current_label: 'Xcode',
      places: [
        { label: 'Xcode', category: 'xcode' },
        { label: 'Old installers', category: 'downloads' },
      ],
      found_bytes: 0,
    });
    await flushPromises();

    expect(rows(view).map(([key, state]) => [key, state])).toEqual([
      ['caches', 'done'],
      ['builds', 'scanning'],
      ['projects', 'done'],
      ['logs', 'done'],
      // "Other" is listed because something is checked there.
      ['other', 'waiting'],
    ]);
  });

  it('shows the disk with what has been found so far', async () => {
    useCleanFlow().setDisk({ mount: '/', total_bytes: 500e9, free_bytes: 60e9 });
    const { wrapper: view, channel } = await mountScanning();

    report(channel, 1, 4, 'Xcode', 12_400_000_000);
    await flushPromises();

    expect(text(view, 'disk-space')).toContain('Found so far ~12.4 GB');
  });

  it('stores the items and opens the results when the scan finds something', async () => {
    const scan = deferred<ScanView>();
    vi.mocked(invoke).mockReturnValueOnce(scan.promise);
    const { push } = await mountScanning();
    const flow = useCleanFlow();

    scan.resolve(scanView);
    await flushPromises();

    expect(flow.state.items).toEqual(scanView.items);
    expect(flow.state.included.has('xcode-1')).toBe(true);
    expect(flow.state.phase).toBe('results');
    // First the finished ring, with Stop gone.
    expect(text(wrapper!, 'done')).toBe('Done. ~626 MB can go.');
    expect(found(wrapper!)).toBe('~626 MB');
    expect(percent(wrapper!)).toBe('100');
    // The rows tick with the figures of the results.
    expect(rows(wrapper!)).toEqual([
      ['caches', 'done', 'Nothing here'],
      ['builds', 'done', '~626 MB'],
      ['projects', 'done', 'Nothing here'],
      ['logs', 'done', 'Nothing here'],
    ]);
    expect(wrapper!.find('[data-action="cancel"]').exists()).toBe(false);
    expect(push).not.toHaveBeenCalled();
    await opened(push);
    expect(push).toHaveBeenCalledTimes(1);
  });

  it('does not open the results when the user left during that moment', async () => {
    vi.mocked(invoke).mockResolvedValueOnce(scanView);
    const { wrapper: view, push } = await mountScanning();
    await flushPromises();

    view.unmount();
    wrapper = undefined;
    await vi.advanceTimersByTimeAsync(800);

    expect(push).not.toHaveBeenCalled();
    expect(useCleanFlow().state.phase).toBe('results');
  });

  it('shows the closing update as the status, not as one more place', async () => {
    const { wrapper: view, channel } = await mountScanning();
    announce(channel);
    report(channel, 6, 6, 'Finishing up', 626_000_000);
    await flushPromises();

    expect(rows(view).map(([, state]) => state)).toEqual(['done', 'done', 'done', 'done']);
    expect(text(view, 'status')).toBe('Finishing up');
  });

  it('counts the found size up instead of jumping to it', async () => {
    stubMotion(false);
    const { wrapper: view, channel } = await mountScanning();

    report(channel, 1, 2, 'Xcode', 626_000_000);
    await flushPromises();

    expect(found(view)).not.toBe('~626 MB');
    // Screen readers get the real figure straight away.
    expect(view.get('[role="progressbar"]').attributes('aria-valuetext')).toContain('~626 MB');
    await vi.advanceTimersByTimeAsync(1000);
    expect(found(view)).toBe('~626 MB');
  });

  it('stays on a calm empty state with a way back when nothing is found', async () => {
    const scan = deferred<ScanView>();
    vi.mocked(invoke).mockReturnValueOnce(scan.promise);
    const { wrapper: view, channel, push } = await mountScanning();
    const flow = useCleanFlow();

    report(channel, 4, 4, 'Logs', 0);
    scan.resolve(emptyScan);
    await flushPromises();

    expect(push).not.toHaveBeenCalled();
    expect(flow.state.phase).toBe('idle');
    expect(view.get('[data-part="empty"]').text()).toContain('Nothing to clean');

    await view.get('[data-action="back"]').trigger('click');
    expect(push).toHaveBeenCalledTimes(1);
    expect(push).toHaveBeenCalledWith('/');
  });

  it('shows the error and retries the scan when asked', async () => {
    const first = deferred<ScanView>();
    const second = deferred<ScanView>();
    vi.mocked(invoke).mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    const { wrapper: view, push } = await mountScanning();
    const flow = useCleanFlow();

    first.reject(new Error('Permission denied'));
    await flushPromises();

    expect(flow.state.phase).toBe('error');
    expect(flow.state.error).toBe('Permission denied');
    const alert = view.get('[role="alert"]');
    expect(alert.text()).toContain('Scan failed');
    expect(alert.text()).toContain('Permission denied');

    await alert.get('button').trigger('click');
    await flushPromises();

    expect(invoke).toHaveBeenCalledTimes(2);
    expect(flow.state.phase).toBe('scanning');
    expect(flow.state.error).toBeNull();

    second.resolve(scanView);
    await flushPromises();

    expect(flow.state.items).toEqual(scanView.items);
    expect(flow.state.phase).toBe('results');
    await opened(push);
  });

  /** Answers `scan_cancel` and `last_scan`; `scan_stream` keeps the queued promises. */
  function backend(saved: ScanView | null) {
    const stream = vi.mocked(invoke).getMockImplementation();
    vi.mocked(invoke).mockImplementation((command: string, args?: unknown) => {
      if (command === 'scan_cancel') {
        return Promise.resolve(undefined);
      }
      if (command === 'last_scan') {
        return Promise.resolve(saved);
      }
      return stream ? stream(command, args) : deferred<ScanView>().promise;
    });
  }

  const commands = () => invoke.mock.calls.map((call) => call[0]);
  const cancelled = { schema: 'kitx9-sweep/error@6', code: 'cancelled', exit_code: 1, message: 'Stopped' };

  it('stops the engine on Stop, freezes, then offers the last results', async () => {
    const scan = deferred<ScanView>();
    vi.mocked(invoke).mockReturnValueOnce(scan.promise);
    const { wrapper: view, channel, push } = await mountScanning();
    backend(scanView);
    const flow = useCleanFlow();
    report(channel, 2, 4, 'Xcode', 500_000_000);
    await flushPromises();

    await view.get('[data-action="cancel"]').trigger('click');
    expect(commands()).toEqual(['scan_stream', 'scan_cancel']);
    expect(view.get('[data-action="cancel"]').attributes('disabled')).toBeDefined();
    expect(view.get('[data-action="cancel"]').text()).toBe('Stopping…');
    expect(view.get('[data-part="stopping"]').text()).toContain('Stopping the scan…');
    expect(view.get('[data-part="scan-orb"]').attributes('data-state')).toBe('stopping');

    // Frozen: late progress changes nothing.
    report(channel, 3, 4, 'Logs', 900_000_000);
    await flushPromises();
    expect(percent(view)).toBe('50');
    expect(found(view)).toBe('~500 MB');

    scan.reject(cancelled);
    await flushPromises();

    expect(commands()).toEqual(['scan_stream', 'scan_cancel', 'last_scan']);
    const stopped = view.get('[data-part="stopped"]');
    expect(stopped.text()).toContain('Scan stopped. Your last results are still there.');
    expect(stopped.text()).toContain('See last results');
    // The ring stays where the scan got to, and no row is still spinning.
    expect(view.get('[data-part="scan-orb"]').attributes('data-state')).toBe('stopped');
    expect(percent(view)).toBe('50');
    expect(rows(view).filter(([, state]) => state === 'scanning' || state === 'waiting')).toEqual([]);
    expect(view.find('[data-icon="spinner"]').exists()).toBe(false);
    expect(view.find('[data-action="cancel"]').exists()).toBe(false);
    expect(flow.state.phase).toBe('idle');
    expect(flow.state.error).toBeNull();
    expect(push).not.toHaveBeenCalled();

    await view.get('[data-action="see-last"]').trigger('click');
    expect(flow.state.items).toEqual(scanView.items);
    expect(flow.state.phase).toBe('results');
    expect(push).toHaveBeenCalledWith('/results');
  });

  it('after a stop with no saved scan offers only Scan again, which starts a new scan', async () => {
    const scan = deferred<ScanView>();
    vi.mocked(invoke).mockReturnValueOnce(scan.promise);
    const { wrapper: view } = await mountScanning();
    backend(null);

    await view.get('[data-action="cancel"]').trigger('click');
    scan.reject(cancelled);
    await flushPromises();

    const stopped = view.get('[data-part="stopped"]');
    expect(stopped.text()).toContain('There are no earlier results yet.');
    expect(stopped.text()).not.toContain('still there');
    expect(view.find('[data-action="see-last"]').exists()).toBe(false);

    await view.get('[data-action="scan-again"]').trigger('click');
    expect(commands().at(-1)).toBe('scan_stream');
    expect(useCleanFlow().state.phase).toBe('scanning');
    expect(view.find('[data-action="cancel"]').attributes('disabled')).toBeUndefined();
  });

  it('shows the results when the scan finished before Stop reached it', async () => {
    const scan = deferred<ScanView>();
    vi.mocked(invoke).mockReturnValueOnce(scan.promise);
    const { wrapper: view, push } = await mountScanning();
    backend(null);

    await view.get('[data-action="cancel"]').trigger('click');
    scan.resolve(scanView);
    await flushPromises();

    expect(useCleanFlow().state.phase).toBe('results');
    await opened(push);
  });

  it('Esc stops the scan too', async () => {
    await mountScanning();
    backend(null);

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();

    expect(commands()).toEqual(['scan_stream', 'scan_cancel']);
    expect(wrapper!.find('[data-part="stopping"]').exists()).toBe(true);
  });

  it('cancels a running scan when the view goes away, but not a finished one', async () => {
    const running = await mountScanning();
    backend(null);
    running.wrapper.unmount();
    wrapper = undefined;
    expect(commands()).toEqual(['scan_stream', 'scan_cancel']);

    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockResolvedValueOnce(scanView);
    const finished = await mountScanning();
    await flushPromises();
    finished.wrapper.unmount();
    wrapper = undefined;
    expect(commands()).toEqual(['scan_stream']);
  });
});
