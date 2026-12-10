// Walks the whole consumer flow through the real router and views, with the
// Tauri commands mocked: Smart Scan -> Scanning -> Results (Map, then List) ->
// Clean -> Cleaned -> Undo -> Results, then History and Settings >
// Developer tools.
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter, type Router } from 'vue-router';
import type { CleanResult, ConsumerItem, DiskSpace, ScanProgress } from './api/consumer';
import type { RunSummary, UndoReport } from './api/runs';
import type { ScanView } from './api/types.gen';

const { invoke, Channel } = vi.hoisted(() => {
  class Channel {
    onmessage: ((message: unknown) => void) | null = null;
  }
  return { invoke: vi.fn(), Channel };
});

vi.mock('@tauri-apps/api/core', () => ({ invoke, Channel }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock('./api/app', () => ({
  getLanguage: vi.fn(async () => 'en'),
  setLanguage: vi.fn(async (lang: string) => lang),
  getHomeDir: vi.fn(async () => '/Users/me'),
}));

import App from './App.vue';
import { useCleanFlow } from './composables/useCleanFlow';
import { currentLang } from './i18n';
import { routes } from './router';

const MB = 1_000_000;
const GB = 1_000_000_000;

function item(id: string, category: ConsumerItem['category'], bytes: number, extra: Partial<ConsumerItem> = {}): ConsumerItem {
  return {
    id,
    schema: 'kitx9-sweep/item@1',
    rule: `${category}.${id}`,
    category,
    path: `/Users/me/${id}`,
    bytes_logical: bytes,
    bytes_reclaimable: bytes,
    estimate: true,
    held_by: [],
    plannable: true,
    reason: '',
    risk: 'regenerable',
    selected: true,
    title: `${id} files`,
    consequence: `${id} comes back on its own.`,
    ...extra,
  } as ConsumerItem;
}

const ITEMS: ConsumerItem[] = [
  item('derived', 'xcode', 600 * MB),
  item('archives', 'xcode', 200 * MB, { risk: 'user_data', selected: false }),
  item('npm', 'node', 150 * MB),
  item('target', 'rust', 80 * MB),
  item('brew', 'package_manager', 40 * MB, { needs_terminal: true }),
];

const DISK: DiskSpace = { mount: '/', total_bytes: 500 * GB, free_bytes: 60 * GB } as DiskSpace;

const CLEAN: CleanResult = {
  run_id: 'run-1',
  item_count: 2,
  moved_bytes: 680 * MB,
  free_before: 60 * GB,
  free_after: 60 * GB,
  skipped: [],
} as unknown as CleanResult;

const UNDO: UndoReport = {
  schema: 'kitx9-sweep/undo@1',
  run_id: 'run-1',
  status: 'completed',
  entries: [],
  restored_count: 2,
  gone_count: 0,
  not_undoable_count: 0,
  skipped_count: 0,
  failed_count: 0,
} as unknown as UndoReport;

const RUN: RunSummary = {
  id: 'run-1',
  started_at: Date.now() - 60_000,
  finished_at: Date.now() - 59_000,
  plan_hash: 'a'.repeat(64),
  approved_by: 'gui',
  items: 2,
  freed: 0,
  pending_trash: 0,
  status: 'completed',
  undone: true,
} as RunSummary;

/** The scan stays open until the test finishes it. */
let finishScan: (view: ScanView) => void = () => {};
let progressChannel: InstanceType<typeof Channel> | null = null;

function mockCommands(): void {
  vi.mocked(invoke).mockImplementation(async (command: string, args?: unknown) => {
    switch (command) {
      case 'disk_space':
        return DISK;
      case 'scan_stream':
        progressChannel = (args as { onProgress: InstanceType<typeof Channel> }).onProgress;
        return new Promise<ScanView>((resolve) => {
          finishScan = resolve;
        });
      case 'clean_selected':
        return CLEAN;
      case 'undo':
        return UNDO;
      case 'runs':
        return { schema: 'kitx9-sweep/runs@1', runs: [RUN] };
      default:
        // The doctor, overview and the like: nothing the flow reads.
        throw new Error(`not mocked: ${command}`);
    }
  });
}

function sendProgress(p: ScanProgress): void {
  progressChannel?.onmessage?.(p);
}

let router: Router;
let wrapper: VueWrapper | null = null;

async function mountApp(): Promise<VueWrapper> {
  router = createRouter({ history: createMemoryHistory(), routes });
  await router.push('/');
  await router.isReady();
  wrapper = mount(App, { attachTo: document.body, global: { plugins: [router] } });
  await flushPromises();
  return wrapper;
}

function path(): string {
  return router.currentRoute.value.path;
}

beforeEach(() => {
  // The clock is the test's: count-ups and holds never depend on how busy the machine is.
  vi.useFakeTimers({
    toFake: ['setTimeout', 'clearTimeout', 'requestAnimationFrame', 'cancelAnimationFrame', 'performance'],
  });
  window.localStorage.clear();
  currentLang.value = 'en';
  useCleanFlow().reset();
  vi.mocked(invoke).mockReset();
  mockCommands();
});

afterEach(() => {
  wrapper?.unmount();
  wrapper = null;
  document.body.innerHTML = '';
  vi.useRealTimers();
});

/** Lets the timers of a count-up, a hold or a leaving row run. */
async function pass(ms: number): Promise<void> {
  await vi.advanceTimersByTimeAsync(ms);
  await flushPromises();
}

describe('consumer flow', () => {
  it('scans, cleans, undoes and comes back, with History and Developer tools reachable', async () => {
    const app = await mountApp();

    // Smart Scan: free space in the corner, one Scan button.
    expect(app.find('[data-view="smart-scan"]').exists()).toBe(true);
    expect(app.get('[data-part="disk-space"]').text()).toContain('60 GB');
    await app.get('[data-action="scan"]').trigger('click');
    await flushPromises();

    // Scanning: progress arrives over the channel.
    expect(path()).toBe('/scanning');
    expect(app.find('[data-view="scanning"]').exists()).toBe(true);
    sendProgress({ done: 1, total: 2, current_label: 'Xcode', found_bytes: 800 * MB } as ScanProgress);
    await flushPromises();
    expect(app.get('[role="progressbar"]').attributes('aria-valuenow')).toBe('50');
    // The size counts up to what was found.
    await pass(1000);
    expect(app.get('[data-part="orb-found"]').text()).toBe('~800 MB');

    finishScan({ schema: 'kitx9-sweep/scan@1', items: ITEMS, totals: {} } as unknown as ScanView);
    // The finished ring stays a moment before the results open.
    await pass(700);

    // Results open on the List; the toolbar names the total and switches to the Map.
    expect(path()).toBe('/results');
    expect(app.get('[data-testid="page-title"]').text()).toBe('Results');
    expect(app.get('[data-testid="page-subtitle"]').text()).toMatch(/^~1\.07 GB found today at \d\d:\d\d$/);
    expect(app.find('[data-part="results-list"]').exists()).toBe(true);
    await app.get('[data-part="toolbar-actions"] [role="radio"][data-value="map"]').trigger('click');
    await flushPromises();
    const map = app.get('[data-part="results-map"]');
    // Every item is a tile inside the frame of its group.
    expect(map.find('[data-frame="group:xcode"]').exists()).toBe(true);
    expect(map.find('[data-block="derived"]').exists()).toBe(true);
    expect(map.find('[data-block="npm"]').exists()).toBe(true);
    // The largest item is selected until the user picks another.
    expect(map.get('aside h2').text()).toBe('derived files');

    // The Details pane follows the pointer, and goes back to the selection.
    await map.get('[data-block="npm"] button').trigger('pointermove');
    expect(map.get('aside h2').text()).toBe('npm files');
    await map.get('[role="group"]').trigger('pointerleave');
    expect(map.get('aside h2').text()).toBe('derived files');

    // Click selects; double-click zooms into the group.
    await map.get('[data-block="target"] button').trigger('click');
    expect(map.get('aside h2').text()).toBe('target files');
    await map.get('[data-block="archives"] button').trigger('dblclick');
    await flushPromises();
    expect(map.get('[data-block="target"]').attributes('data-hidden')).toBe('true');
    expect(map.get('[data-block="archives"]').attributes('data-hidden')).toBeUndefined();
    // The risky archive starts left out: its tile is striped.
    expect(map.get('[data-block="archives"] button').attributes('data-fade')).toBe('excluded');

    // An item that needs a terminal is locked in the Details pane.
    await map.get('[data-part="crumb-root"]').trigger('click');
    await flushPromises();
    await map.get('[data-block="brew"] button').trigger('click');
    expect(map.find('[data-part="left-out"]').exists()).toBe(true);
    expect((map.get('[data-part="include"]').element as HTMLInputElement).disabled).toBe(true);

    // Leave the Rust build out from the Details pane: its tile turns striped.
    await map.get('[data-block="target"] button').trigger('click');
    await map.get('[data-part="include"]').setValue(false);
    expect(map.get('[data-block="target"] button').attributes('data-fade')).toBe('excluded');

    // The List shows the same ticks, and the same item is selected.
    const listButton = app.findAll('button').find((b) => b.text() === 'List');
    expect(listButton).toBeDefined();
    await listButton!.trigger('click');
    const list = app.get('[data-part="results-list"]');
    expect((list.get('[data-item-id="target"] input').element as HTMLInputElement).checked).toBe(false);
    expect((list.get('[data-item-id="npm"] input').element as HTMLInputElement).checked).toBe(true);
    expect(list.get('[data-item-id="target"]').attributes('aria-current')).toBe('true');
    // A row picked here is the one the Map shows.
    await list.get('[data-item-id="npm"]').trigger('click');
    await app.get('[data-part="toolbar-actions"] [role="radio"][data-value="map"]').trigger('click');
    expect(app.get('[data-part="results-map"] aside h2').text()).toBe('npm files');
    await app.get('[data-part="toolbar-actions"] [role="radio"][data-value="list"]').trigger('click');
    await pass(400);
    expect(app.get('[data-part="clean-bar"] [data-part="summary"]').text()).toBe('~750 MB selected · 2 items');

    // Safe items go to the Trash at once: no sheet, no code.
    await app.get('[data-action="clean"]').trigger('click');
    expect(document.body.querySelector('[role="dialog"]')).toBeNull();
    await flushPromises();

    expect(invoke).toHaveBeenCalledWith('clean_selected', {
      itemIds: ['derived', 'npm'],
      confirmedCheckFirst: false,
      onProgress: expect.anything(),
    });

    // Cleaned, once the rows have left: moved to Trash, never "freed".
    await pass(1000);
    expect(path()).toBe('/cleaned');
    // The size counts up to its value.
    await pass(1000);
    expect(app.get('[data-part="headline"]').text()).toBe('~680 MB moved to Trash');
    expect(app.text()).not.toMatch(/freed/i);
    await app.get('[data-action="undo"]').trigger('click');
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('undo', { runId: 'run-1' });
    // Undo goes back to Results: the rows are there again, and a toast says so.
    expect(path()).toBe('/results');
    expect(app.find('[data-part="results-list"] [data-item-id="derived"]').exists()).toBe(true);
    expect(app.find('[data-leaving]').exists()).toBe(false);
    expect(app.get('[data-part="undo-toast-restored"]').text()).toBe('Restored 2 items.');

    // Smart Scan still offers those results.
    await app.get('[data-nav="smart-scan"]').trigger('click');
    await flushPromises();
    expect(path()).toBe('/');
    expect(app.find('[data-view="smart-scan"]').exists()).toBe(true);
    expect(app.find('[data-action="last-results"]').exists()).toBe(true);

    // History, from the sidebar.
    await app.get('[data-nav="history"]').trigger('click');
    await flushPromises();
    expect(path()).toBe('/history');
    expect(app.findAll('[data-part="history-row"]')).toHaveLength(1);

    // Settings > Developer tools holds the developer pages.
    await app.get('[data-nav="settings"]').trigger('click');
    await flushPromises();
    expect(path()).toBe('/settings');
    await app.get('[data-testid="advanced-toggle"]').trigger('click');
    const advanced = app.findAll('[data-advanced]').map((link) => link.attributes('data-advanced'));
    expect(advanced).toEqual(['scan', 'plan', 'approve', 'runs', 'doctor']);
    await app.get('[data-advanced="approve"]').trigger('click');
    await flushPromises();
    expect(path()).toBe('/advanced/approve');
  });
});
