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

function places(view: VueWrapper) {
  return view.findAll('[data-part="places"] li').map((row) => ({
    state: row.attributes('data-state'),
    label: row.get('[data-part="place-label"]').text(),
    size: row.get('[data-part="place-size"]').text(),
  }));
}

const text = (view: VueWrapper, part: string) => view.get(`[data-part="${part}"]`).text();

/** The finished ring stays a moment before the results open. */
const opened = (push: unknown) =>
  vi.waitFor(() => expect(push).toHaveBeenCalledWith('/results'), { timeout: 2000 });

/** Reduced motion shows every number at once; the count-up has its own test. */
function stubMotion(reduce: boolean): void {
  vi.stubGlobal('matchMedia', () => ({ matches: reduce }));
}

beforeEach(() => {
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
});

describe('ScanningView', () => {
  it('starts one scan on mount and moves the ring, the percent and the found size', async () => {
    const { wrapper: view, channel } = await mountScanning();
    const flow = useCleanFlow();

    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke.mock.calls[0][0]).toBe('scan_stream');
    expect(flow.state.phase).toBe('scanning');
    expect(view.get('[role="progressbar"]').attributes('aria-valuenow')).toBe('0');
    expect(text(view, 'percent')).toBe('0');
    expect(text(view, 'status')).toBe('Scanning…');

    report(channel, 3, 12, 'Xcode', 626_000_000);
    await flushPromises();

    expect(text(view, 'percent')).toBe('25');
    expect(text(view, 'found')).toBe('~626 MB');
    expect(view.get('[role="progressbar"]').attributes()).toMatchObject({
      'aria-valuenow': '25',
      'aria-valuetext': '25 percent done, ~626 MB found so far',
    });
    expect(text(view, 'status')).toBe('Scanning Xcode…');
    expect(flow.state.progress).toMatchObject({ done: 3, total: 12, found_bytes: 626_000_000 });

    report(channel, 11, 12, 'Xcode', 1_043_000_000);
    await flushPromises();

    // Never 100 % before the last location.
    expect(text(view, 'percent')).toBe('91');
    expect(text(view, 'found')).toBe('~1.04 GB');
  });

  it('lists the places in turn and ticks each one once a later place is reported', async () => {
    const { wrapper: view, channel } = await mountScanning();
    expect(places(view)).toEqual([]);

    report(channel, 1, 6, 'Xcode', 626_000_000);
    report(channel, 2, 6, 'Xcode', 640_000_000);
    report(channel, 3, 6, 'Node.js', 825_000_000);
    report(channel, 4, 6, 'Logs', 825_000_000);
    report(channel, 5, 6, 'Rust', 825_000_000);
    await flushPromises();

    expect(places(view)).toEqual([
      { state: 'done', label: 'Xcode', size: '~640 MB' },
      { state: 'done', label: 'Node.js', size: '~185 MB' },
      { state: 'done', label: 'Logs', size: 'Nothing here' },
      { state: 'active', label: 'Rust', size: 'Scanning…' },
    ]);
    expect(text(view, 'status')).toBe('Scanning Rust…');

    // Several workers scan at once, so an earlier place can be reported again.
    report(channel, 6, 6, 'Xcode', 900_000_000);
    await flushPromises();

    expect(places(view)[0]).toEqual({ state: 'done', label: 'Xcode', size: '~715 MB' });
    expect(places(view).at(-1)).toEqual({ state: 'active', label: 'Rust', size: 'Scanning…' });
    expect(text(view, 'status')).toBe('Scanning Rust…');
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
    expect(text(wrapper!, 'found')).toBe('~626 MB');
    expect(text(wrapper!, 'percent')).toBe('100');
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
    await new Promise((resolve) => setTimeout(resolve, 800));

    expect(push).not.toHaveBeenCalled();
    expect(useCleanFlow().state.phase).toBe('results');
  });

  it('shows the closing update as the status, not as one more place', async () => {
    const { wrapper: view, channel } = await mountScanning();
    channel.onmessage?.({
      done: 1,
      total: 2,
      current_label: 'Xcode',
      places: [{ label: 'Xcode' }, { label: 'Logs' }],
      found_bytes: 626_000_000,
    });
    report(channel, 2, 2, 'Finishing up', 626_000_000);
    await flushPromises();

    expect(places(view).map((p) => [p.label, p.state])).toEqual([
      ['Xcode', 'done'],
      ['Logs', 'done'],
    ]);
    expect(text(view, 'status')).toBe('Finishing up');
  });

  it('counts the found size up instead of jumping to it', async () => {
    stubMotion(false);
    const { wrapper: view, channel } = await mountScanning();

    report(channel, 1, 2, 'Xcode', 626_000_000);
    await flushPromises();

    expect(text(view, 'found')).not.toBe('~626 MB');
    // Screen readers get the real figure straight away.
    expect(view.get('[role="progressbar"]').attributes('aria-valuetext')).toContain('~626 MB');
    await vi.waitFor(() => expect(text(view, 'found')).toBe('~626 MB'), { timeout: 2000 });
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

  it('lists every place up front as done, current or queued', async () => {
    const { wrapper: view, channel } = await mountScanning();
    const root = '/Users/u/Developer';
    channel.onmessage?.({
      done: 1,
      total: 3,
      current_label: 'Xcode',
      places: [{ label: 'Xcode' }, { label: 'Project builds', root }, { label: 'Logs' }],
      found_bytes: 626_000_000,
    });
    await flushPromises();

    expect(places(view)).toEqual([
      { state: 'active', label: 'Xcode', size: 'Scanning…' },
      { state: 'queued', label: 'Project builds', size: 'Waiting' },
      { state: 'queued', label: 'Logs', size: 'Waiting' },
    ]);
    expect(view.findAll('[data-part="place-root"]').map((r) => r.text())).toEqual([root]);
    expect(text(view, 'status')).toBe('Scanning Xcode…');

    channel.onmessage?.({
      done: 2,
      total: 3,
      current_label: 'Project builds',
      current_root: root,
      found_bytes: 900_000_000,
    });
    await flushPromises();

    expect(places(view).map((p) => p.state)).toEqual(['done', 'active', 'queued']);
    expect(text(view, 'status')).toBe(`Looking in ${root}…`);
  });

  it('keeps two project folders as two places', async () => {
    const { wrapper: view, channel } = await mountScanning();
    channel.onmessage?.({
      done: 1,
      total: 2,
      current_label: 'Project builds',
      current_root: '/p/a',
      places: [
        { label: 'Project builds', root: '/p/a' },
        { label: 'Project builds', root: '/p/b' },
      ],
      found_bytes: 0,
    });
    await flushPromises();
    expect(view.findAll('[data-part="place-root"]').map((r) => r.text())).toEqual(['/p/a', '/p/b']);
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
    expect(view.get('[role="progressbar"]').attributes('data-stopped')).toBe('true');

    // Frozen: late progress changes nothing.
    report(channel, 3, 4, 'Logs', 900_000_000);
    await flushPromises();
    expect(text(view, 'percent')).toBe('50');
    expect(places(view).map((p) => p.label)).toEqual(['Xcode']);

    scan.reject(cancelled);
    await flushPromises();

    expect(commands()).toEqual(['scan_stream', 'scan_cancel', 'last_scan']);
    const stopped = view.get('[data-part="stopped"]');
    expect(stopped.text()).toContain('Scan stopped. Your last results are still there.');
    // The ring and the list stay where the scan got to, with nothing spinning.
    expect(text(view, 'percent')).toBe('50');
    expect(places(view)).toEqual([{ state: 'active', label: 'Xcode', size: 'Stopped' }]);
    expect(view.find('[data-part="spinner"]').exists()).toBe(false);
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
