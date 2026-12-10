import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { ConsumerItem } from '../../api/consumer';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), Channel: class {} }));

import { invoke } from '@tauri-apps/api/core';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { toolbarTextFor } from '../../composables/useToolbar';
import { currentLang } from '../../i18n';
import viCatalog from '../../i18n/vi.json';
import ResultsView from './ResultsView.vue';

const MB = 1_000_000;

function item(id: string, bytes: number, extra: Partial<ConsumerItem> = {}): ConsumerItem {
  return {
    schema: 'kitx9-sweep/item@3',
    id,
    path: `/Users/u/Library/${id}`,
    category: 'xcode',
    risk: 'regenerable',
    bytes_logical: bytes,
    bytes_reclaimable: bytes,
    estimate: true,
    reason: 'Reason',
    cost: null,
    rule: `xcode.${id}`,
    held_by: [],
    selected: true,
    plannable: true,
    ...extra,
  };
}

const items = [
  item('derived-data', 440 * MB, {
    title: 'Xcode build files',
    consequence: 'The next Xcode build of each project starts from scratch.',
  }),
  item('npm-cache', 189 * MB, { category: 'node', rule: 'node.npm-cache' }),
  item('archives', 157 * MB, { rule: 'xcode.archives', risk: 'user_data', title: 'Xcode archives', selected: false }),
  item('device-support', 12 * MB, {
    selected: false,
    plannable: false,
    held_by: [{ pid: 42, name: 'Xcode' }],
    exclusion: { code: 'held', message: 'In use by a running process, so it is never planned.' },
  }),
];

const cleanResult = {
  run_id: 'run-1',
  moved_bytes: 440 * MB,
  item_count: 1,
  skipped: [],
  free_before: 1,
  free_after: 2,
};

const flow = useCleanFlow();
/** The cleans asked of the backend; the Details pane makes calls of its own. */
const cleans = () => vi.mocked(invoke).mock.calls.filter(([command]) => command === 'clean_selected');
const mounted: VueWrapper[] = [];

/** The clean ends once the moved rows have left and the Cleaned screen is open. */
const cleaned = (router: { currentRoute: { value: { path: string } } }) =>
  vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/cleaned'), { timeout: 3000 });

async function openView(slots: Record<string, string> = {}) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { render: () => null } },
      { path: '/results', name: 'results', component: ResultsView },
      { path: '/cleaned', component: { render: () => null } },
    ],
  });
  await router.push('/results');
  const wrapper = mount(ResultsView, { attachTo: document.body, global: { plugins: [router] }, slots });
  mounted.push(wrapper);
  return { wrapper, router };
}

beforeEach(() => {
  currentLang.value = 'en';
  vi.mocked(invoke).mockReset();
  flow.reset();
  flow.setItems(items);
  flow.setPhase('results');
});

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount();
  document.body.innerHTML = '';
});

describe('ResultsView', () => {
  it('names the total found in the toolbar and opens on the list, with Map first in the toggle', async () => {
    const { wrapper } = await openView({ map: '<div data-slot="map">Space map</div>' });
    expect(toolbarTextFor('results')).toEqual({ title: 'Results', subtitle: '~798 MB found' });
    expect(wrapper.find('h1').exists()).toBe(false);
    expect(wrapper.findAll('[role="radio"]').map((r) => r.text())).toEqual(['List', 'Map']);
    expect(wrapper.find('[data-slot="map"]').exists()).toBe(false);
    const groups = wrapper.findAll('[data-part="results-list"] [data-group]');
    expect(groups.map((g) => g.attributes('data-group'))).toEqual(['xcode', 'node']);
    expect(groups[0]!.get('h2').text()).toBe('Xcode');
  });

  it('switches from the list to the map slot and back', async () => {
    const { wrapper } = await openView({ map: '<div data-slot="map">Space map</div>' });
    await wrapper.get('[data-value="map"]').trigger('click');
    expect(wrapper.find('[data-slot="map"]').exists()).toBe(true);
    expect(wrapper.find('[data-part="results-list"]').exists()).toBe(false);

    await wrapper.get('[data-value="list"]').trigger('click');
    expect(wrapper.find('[data-slot="map"]').exists()).toBe(false);
    expect(wrapper.find('[data-part="results-list"]').exists()).toBe(true);
  });

  it('names rows by their title, marks Check first items and locks items the engine will not plan', async () => {
    const { wrapper } = await openView();
    const row = (id: string) => wrapper.get(`[data-item-id="${id}"]`);

    expect(row('derived-data').get('[data-testid="name"]').text()).toBe('Xcode build files');
    expect(row('derived-data').get('[data-testid="path-line"]').text()).toBe('/Users/u/Library/derived-data');
    // What it costs to remove is in the Details pane, not on the row.
    expect(row('derived-data').text()).not.toContain('starts from scratch');
    // Sizes from the scan keep their ~.
    expect(row('derived-data').text()).toContain('~440 MB');
    // No title from the backend: the rule in words, never the rule id.
    expect(row('npm-cache').get('[data-testid="name"]').text()).toBe('Npm cache');
    expect(wrapper.text()).not.toContain('node.npm-cache');

    expect(row('archives').get('[data-testid="check-first"]').text()).toBe('Check first');
    expect(row('derived-data').find('[data-testid="check-first"]').exists()).toBe(false);

    // Every row says, in a few words, whether the item comes back.
    const label = row('derived-data').get('[data-testid="risk-label"]');
    expect(label.text()).toBe('Rebuilds itself');
    expect(label.find('svg').exists()).toBe(true);

    expect(row('device-support').get('input').attributes('disabled')).toBeDefined();
    expect(row('device-support').get('[data-testid="left-out"]').text()).toBe(
      'In use by Xcode. Close it, then scan again.',
    );
  });

  it('selects a row on click and shows its details, without ticking it', async () => {
    const { wrapper } = await openView();
    const details = () => wrapper.get('[data-part="inspector"]');
    // The first row is selected from the start.
    expect(wrapper.get('[aria-current="true"]').attributes('data-item-id')).toBe('derived-data');
    expect(details().get('h2').text()).toBe('Xcode build files');
    expect(details().get('[data-part="consequence"]').text()).toBe(
      'The next Xcode build of each project starts from scratch.',
    );

    await wrapper.get('[data-item-id="archives"]').trigger('click');
    expect(wrapper.findAll('[aria-current="true"]').map((r) => r.attributes('data-item-id'))).toEqual([
      'archives',
    ]);
    expect(details().get('h2').text()).toBe('Xcode archives');
    expect(flow.state.included.has('archives')).toBe(false);

    // The pane's box ticks the same item as the row's.
    await details().get('[data-part="include"]').setValue(true);
    expect(flow.state.included.has('archives')).toBe(true);
    expect((wrapper.get('[data-item-id="archives"] input').element as HTMLInputElement).checked).toBe(true);
  });

  it('rescans from the toolbar', async () => {
    const { wrapper, router } = await openView();
    const push = vi.spyOn(router, 'push').mockResolvedValue(undefined);
    await wrapper.get('[data-action="rescan"]').trigger('click');
    expect(push).toHaveBeenCalledWith('/scanning');
  });

  it('updates the Clean bar as rows are ticked', async () => {
    const { wrapper } = await openView();
    const summary = () => wrapper.get('[data-part="clean-bar"] [data-part="summary"]').text();
    // The size counts to its new value, so it is waited for.
    const reads = (text: string) => vi.waitFor(() => expect(summary()).toBe(text));
    const meter = () => wrapper.get('[data-part="clean-bar"] [role="meter"]');
    // Plannable, non-risky items start ticked; the Check first and the locked item do not.
    expect(summary()).toBe('~629 MB selected · 2 items');
    // The meter: what is ticked out of what was found.
    expect(meter().attributes('aria-valuenow')).toBe('79');
    expect(meter().attributes('aria-valuetext')).toBe('~629 MB of ~798 MB selected');
    const clean = wrapper.get('[data-action="clean"]');

    await wrapper.get('[data-item-id="derived-data"] input').setValue(false);
    await reads('~189 MB selected · 1 item');
    expect(meter().attributes('aria-valuenow')).toBe('24');

    await wrapper.get('[data-item-id="archives"] input').setValue(true);
    await reads('~346 MB selected · 2 items');

    await wrapper.get('[data-item-id="npm-cache"] input').setValue(false);
    await wrapper.get('[data-item-id="archives"] input').setValue(false);
    expect(summary()).toBe('Nothing selected');
    expect(meter().attributes('aria-valuenow')).toBe('0');
    expect(clean.attributes('disabled')).toBeDefined();
  });

  it('cleans a safe-only selection at once, with no sheet, and opens the Cleaned screen', async () => {
    vi.mocked(invoke).mockResolvedValue(cleanResult);
    const { wrapper, router } = await openView();
    await wrapper.get('[data-action="clean"]').trigger('click');
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
    await cleaned(router);

    expect(cleans()).toHaveLength(1);
    expect(invoke).toHaveBeenCalledWith('clean_selected', {
      itemIds: ['derived-data', 'npm-cache'],
      confirmedCheckFirst: false,
      onProgress: expect.anything(),
    });
    expect(flow.state.result).toEqual(cleanResult);
    expect(flow.state.phase).toBe('cleaned');
    expect(flow.state.undoOffer?.run_id).toBe(cleanResult.run_id);
    expect(router.currentRoute.value.path).toBe('/cleaned');
  });

  it('shows the progress in the Clean bar while the items move to the Trash', async () => {
    let finish!: (value: typeof cleanResult) => void;
    vi.mocked(invoke).mockReturnValue(new Promise<typeof cleanResult>((resolve) => (finish = resolve)));
    const { wrapper, router } = await openView();
    const bar = () => wrapper.get('[data-part="clean-bar"]');
    await wrapper.get('[data-action="clean"]').trigger('click');
    expect(bar().get('[data-part="summary"]').text()).toBe('Moving to Trash…');
    expect(bar().get('[data-part="note"]').text()).toBe('You can undo this.');
    // How far along is not known until the backend answers.
    expect(bar().get('[role="progressbar"]').attributes('aria-valuenow')).toBeUndefined();
    expect(wrapper.get('[data-action="clean"]').attributes('disabled')).toBeDefined();
    // Nothing joins or leaves a clean that is running.
    flow.setIncluded('derived-data', false);
    expect(flow.state.included.has('derived-data')).toBe(true);
    expect(wrapper.find('[data-leaving]').exists()).toBe(false);

    finish(cleanResult);
    await flushPromises();
    // The rows leave one after another, counted in the bar.
    expect(bar().get('[data-part="summary"]').text()).toBe('Moving to Trash… 1 of 2');
    expect(wrapper.findAll('[data-leaving]').map((r) => r.attributes('data-item-id'))).toEqual(['derived-data']);
    await vi.waitFor(() => expect(bar().get('[data-part="summary"]').text()).toBe('Moving to Trash… 2 of 2'));
    expect(bar().get('[role="progressbar"]').attributes('aria-valuenow')).toBe('2');
    expect(wrapper.findAll('[data-leaving]').map((r) => r.attributes('data-item-id'))).toEqual([
      'derived-data',
      'npm-cache',
    ]);
    // The Cleaned screen waits for the last row to be gone.
    expect(router.currentRoute.value.path).toBe('/results');
    await cleaned(router);
  });

  it('takes each row off as the backend reports it moved, before the clean has ended', async () => {
    let report!: (p: unknown) => void;
    let finish!: (value: typeof cleanResult) => void;
    vi.mocked(invoke).mockImplementation((command: string, args?: unknown) => {
      if (command !== 'clean_selected') return new Promise(() => {});
      report = (args as { onProgress: { onmessage: (p: unknown) => void } }).onProgress.onmessage;
      return new Promise<typeof cleanResult>((resolve) => (finish = resolve));
    });
    const { wrapper, router } = await openView();
    await wrapper.get('[data-action="clean"]').trigger('click');
    const leaving = () => wrapper.findAll('[data-leaving]').map((r) => r.attributes('data-item-id'));

    report({ done: 1, total: 2, item_id: 'npm-cache', moved: true });
    await flushPromises();
    expect(leaving()).toEqual(['npm-cache']);
    expect(wrapper.get('[data-part="clean-bar"] [data-part="summary"]').text()).toBe('Moving to Trash… 1 of 2');

    finish(cleanResult);
    await cleaned(router);
    expect(leaving()).toEqual(['derived-data', 'npm-cache']);
  });

  it('keeps the rows the clean skipped, and brings the others back after an Undo', async () => {
    vi.mocked(invoke).mockResolvedValue({
      ...cleanResult,
      skipped: [{ id: 'npm-cache', title: 'npm cache', reason: 'In use' }],
    });
    const { wrapper, router } = await openView();
    await wrapper.get('[data-action="clean"]').trigger('click');
    await cleaned(router);
    const leaving = () => wrapper.findAll('[data-leaving]').map((r) => r.attributes('data-item-id'));
    expect(leaving()).toEqual(['derived-data']);

    flow.setUndoReport({ restored_count: 1 } as Parameters<typeof flow.setUndoReport>[0]);
    await flushPromises();
    expect(leaving()).toEqual([]);
  });

  it('cleans with Cmd+Backspace, but not from the search field or with nothing ticked', async () => {
    vi.mocked(invoke).mockResolvedValue(cleanResult);
    const { wrapper, router } = await openView();
    const press = async (target: Element = document.body) => {
      target.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Backspace', metaKey: true, bubbles: true, cancelable: true }),
      );
      await flushPromises();
    };

    // In the search field it deletes text.
    await press(wrapper.get('[data-part="search"]').element);
    expect(cleans()).toHaveLength(0);

    flow.setIncluded('derived-data', false);
    flow.setIncluded('npm-cache', false);
    await press();
    expect(cleans()).toHaveLength(0);

    flow.setIncluded('npm-cache', true);
    await press();
    expect(cleans()).toHaveLength(1);
    await cleaned(router);
  });

  it('asks first on Cmd+Backspace too when a Check first item is ticked', async () => {
    const { wrapper } = await openView();
    await wrapper.get('[data-item-id="archives"] input').setValue(true);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Backspace', metaKey: true, cancelable: true }));
    await flushPromises();
    expect(wrapper.find('[role="dialog"]').exists()).toBe(true);
    // The default button has the focus, so Return confirms.
    expect(document.activeElement).toBe(wrapper.get('[role="dialog"] [data-action="confirm"]').element);
    expect(cleans()).toHaveLength(0);
  });

  it('locks an item that needs a command in Terminal and never sends it to the clean', async () => {
    vi.mocked(invoke).mockResolvedValue(cleanResult);
    flow.setItems(items.map((i) => (i.id === 'npm-cache' ? { ...i, needs_terminal: true } : i)));
    const { wrapper, router } = await openView();
    const row = wrapper.get('[data-item-id="npm-cache"]');
    const box = row.get('input');
    expect(box.attributes('disabled')).toBeDefined();
    expect((box.element as HTMLInputElement).checked).toBe(false);
    expect(row.get('[data-testid="left-out"]').text()).toBe(
      'Needs a command in Terminal, so it is not cleaned here.',
    );
    // The map toggles through the flow, not the row's box.
    flow.setIncluded('npm-cache', true);
    expect(flow.state.included.has('npm-cache')).toBe(false);

    await wrapper.get('[data-action="clean"]').trigger('click');
    await cleaned(router);
    expect(invoke).toHaveBeenCalledWith('clean_selected', {
      itemIds: ['derived-data'],
      confirmedCheckFirst: false,
      onProgress: expect.anything(),
    });
  });

  it('asks once for a selection with a Check first item, listing only those, and passes consent', async () => {
    vi.mocked(invoke).mockResolvedValue(cleanResult);
    const { wrapper, router } = await openView();
    await wrapper.get('[data-item-id="archives"] input').setValue(true);
    await wrapper.get('[data-action="clean"]').trigger('click');

    const dialog = wrapper.get('[role="dialog"]');
    expect(dialog.get('h2').text()).toBe('Move 1 item you should check?');
    expect(dialog.findAll('[data-testid="check-first"] li [data-testid="name"]').map((n) => n.text())).toEqual([
      'Xcode archives',
    ]);
    expect(dialog.get('[data-testid="with-others"]').text()).toBe('With 2 other items, ~786 MB goes to Trash.');
    // No extra tick and no code.
    expect(dialog.find('input').exists()).toBe(false);
    expect(cleans()).toHaveLength(0);

    await dialog.get('[data-action="confirm"]').trigger('click');
    await cleaned(router);

    expect(cleans()).toHaveLength(1);
    expect(invoke).toHaveBeenCalledWith('clean_selected', {
      itemIds: ['derived-data', 'npm-cache', 'archives'],
      confirmedCheckFirst: true,
      onProgress: expect.anything(),
    });
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
  });

  it('cancelling the Check first sheet cleans nothing', async () => {
    const { wrapper } = await openView();
    await wrapper.get('[data-item-id="archives"] input').setValue(true);
    await wrapper.get('[data-action="clean"]').trigger('click');
    await wrapper.get('[role="dialog"] [data-action="cancel"]').trigger('click');
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
    expect(cleans()).toHaveLength(0);
  });

  it('shows a failed clean on the results and keeps the selection', async () => {
    vi.mocked(invoke).mockRejectedValue({ code: 'held', message: 'Files are in use' });
    const { wrapper, router } = await openView();
    await wrapper.get('[data-action="clean"]').trigger('click');
    await flushPromises();

    expect(wrapper.get('[role="alert"]').text()).toBe('Files are in use (held)');
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
    expect(flow.state.phase).toBe('results');
    expect(flow.state.result).toBeNull();
    expect(flow.state.included.size).toBe(2);
    expect(wrapper.find('[data-leaving]').exists()).toBe(false);
    expect(wrapper.get('[data-action="clean"]').attributes('disabled')).toBeUndefined();
    expect(router.currentRoute.value.path).toBe('/results');
  });

  it('says so when the scan found nothing', async () => {
    flow.setItems([]);
    const { wrapper, router } = await openView();
    expect(wrapper.get('[data-state="empty"]').text()).toContain('Nothing to clean was found.');
    expect(wrapper.find('[data-action="clean"]').exists()).toBe(false);

    await wrapper.get('[data-state="empty"] button').trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.path).toBe('/');
  });
});

describe('Projects in the results', () => {
  const DAY = 86_400_000;
  const project = (id: string, path: string, days: number, extra: Partial<ConsumerItem> = {}) =>
    item(id, 50 * MB, {
      path,
      category: 'project_build',
      rule: 'projects.rust-target',
      last_used_ms: Date.now() - days * DAY - 1000,
      ...extra,
    });

  beforeEach(() => {
    // No project folders saved: the detected ones are the code folders.
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === 'get_settings') return { project_roots: [] };
      if (command === 'detected_project_folders') return ['/home/u/code', '/home/u/Developer'];
      return undefined;
    });
    flow.setItems([
      ...items,
      project('old', '/home/u/code/invoice-api/target', 41),
      project('fresh', '/home/u/code/photo-sorter/node_modules', 3, { selected: false, risk: 'redownload' }),
    ]);
  });

  it('lists a Projects group first, one row per build folder', async () => {
    const { wrapper } = await openView();
    const group = wrapper.findAll('[data-part="results-list"] [data-group]')[0]!;
    expect(group.attributes('data-group')).toBe('project_build');
    expect(group.get('h2').text()).toBe('Projects');
    await flushPromises();
    expect(group.get('[data-part="group-caption"]').text()).toBe('2 build folders in 1 code folder');

    const row = wrapper.get('[data-item-id="old"]');
    expect(row.get('[data-testid="project-name"]').text()).toBe('invoice-api');
    expect(row.get('[data-testid="project-kind"]').text()).toBe('target');
    expect(row.get('[data-testid="path-line"]').text()).toBe('/home/u/code/invoice-api · Last used 41 days ago');
  });

  it('counts the code folders the build folders are in', async () => {
    flow.setItems([
      project('a', '/home/u/code/a/target', 41),
      project('b', '/home/u/code/b/target', 41),
      project('c', '/home/u/Developer/c/target', 41),
    ]);
    const { wrapper } = await openView();
    await flushPromises();
    expect(wrapper.get('[data-part="group-caption"]').text()).toBe('3 build folders in 2 code folders');
  });

  it('counts the saved project folders when there are any', async () => {
    vi.mocked(invoke).mockImplementation(async (command) =>
      command === 'get_settings' ? { project_roots: ['/srv/work/'] } : undefined,
    );
    flow.setItems([project('a', '/srv/work/a/target', 41)]);
    const { wrapper } = await openView();
    await flushPromises();
    expect(wrapper.get('[data-part="group-caption"]').text()).toBe('1 build folder in 1 code folder');
    expect(invoke).not.toHaveBeenCalledWith('detected_project_folders');
  });

  it('leaves the code folders out of the caption when one is under none of them', async () => {
    flow.setItems([project('a', '/home/u/code/a/target', 41), project('b', '/srv/b/target', 41)]);
    const { wrapper } = await openView();
    await flushPromises();
    expect(wrapper.get('[data-part="group-caption"]').text()).toBe('2 build folders');
  });

  it('leaves a recent project unticked with the reason, and lets the user tick it', async () => {
    const { wrapper } = await openView();
    const row = wrapper.get('[data-item-id="fresh"]');
    const box = row.get('input[type="checkbox"]');
    expect((box.element as HTMLInputElement).checked).toBe(false);
    expect((box.element as HTMLInputElement).disabled).toBe(false);
    expect(row.get('[data-testid="left-out"]').text()).toBe('Used 3 days ago. Recent projects are left out.');

    await box.trigger('change');
    expect(flow.state.included.has('fresh')).toBe(true);
    expect(row.find('[data-testid="left-out"]').exists()).toBe(false);
    expect(row.get('[data-testid="path-line"]').text()).toContain('Last used 3 days ago');
  });

  it('says it in Vietnamese', async () => {
    currentLang.value = 'vi';
    const { wrapper } = await openView();
    expect(wrapper.get('[data-group="project_build"] h2').text()).toBe(viCatalog.results.groups.projects);
    expect(wrapper.get('[data-item-id="old"] [data-testid="path-line"]').text()).toContain(
      viCatalog.results.project.lastUsed_other.replace('{count}', '41'),
    );
  });
});

describe('The first ticks follow the engine', () => {
  const DAY = 86_400_000;
  const minAge = { code: 'min_age', message: "Modified more recently than the rule's minimum age." };

  /** The shapes the engine sends for each case. */
  const scanned = [
    item('normal', 10 * MB),
    item('young-temp', 20 * MB, { category: 'temp', selected: false, plannable: false, exclusion: minAge }),
    item('young-project', 30 * MB, {
      category: 'project_build',
      path: '/home/u/code/app/target',
      last_used_ms: Date.now() - 3 * DAY - 1000,
      selected: false,
      plannable: false,
      exclusion: minAge,
    }),
    item('held', 0, {
      selected: false,
      plannable: false,
      held_by: [{ pid: 0, name: 'unknown' }],
      exclusion: { code: 'held', message: 'In use by a running process, so it is never planned.' },
    }),
    item('mine', 40 * MB, { risk: 'user_data', selected: false, consequence: 'Old builds cannot be made again.' }),
    item('unpicked', 50 * MB, { selected: false }),
  ];

  async function openList() {
    flow.setItems(scanned);
    const { wrapper } = await openView();
    const row = (id: string) => wrapper.get(`[data-item-id="${id}"]`);
    const box = (id: string) => row(id).get('input').element as HTMLInputElement;
    const reason = (id: string) => row(id).get('[data-testid="left-out"]').text();
    return { wrapper, row, box, reason };
  }

  it('ticks a normal item and gives it no reason', async () => {
    const { row, box } = await openList();
    expect(box('normal').checked).toBe(true);
    expect(row('normal').find('[data-testid="left-out"]').exists()).toBe(false);
    expect([...flow.state.included]).toEqual(['normal']);
  });

  it('leaves an item inside its minimum age unticked, with the reason', async () => {
    const { box, reason } = await openList();
    expect(box('young-temp').checked).toBe(false);
    expect(box('young-temp').disabled).toBe(true);
    expect(reason('young-temp')).toBe('Changed recently, so it is left out for now.');
    expect(box('young-project').checked).toBe(false);
    expect(reason('young-project')).toBe('Used 3 days ago. Recent projects are left out.');
  });

  it('leaves an item in use unticked and locked, with the reason', async () => {
    const { box, reason } = await openList();
    expect(box('held').checked).toBe(false);
    expect(box('held').disabled).toBe(true);
    expect(reason('held')).toBe('In use right now. Close the app using it, then scan again.');
  });

  it('leaves a "Check first" item unticked but tickable, with the reason and what it costs', async () => {
    const { wrapper, row, box } = await openList();
    expect(box('mine').checked).toBe(false);
    expect(box('mine').disabled).toBe(false);
    expect(row('mine').get('[data-testid="check-first"]').text()).toBe('Check first');
    await row('mine').trigger('click');
    const details = wrapper.get('[data-part="inspector"]');
    expect(details.get('[data-part="left-out"]').text()).toBe(
      'May hold files you want to keep. Tick it once you have checked.',
    );
    expect(details.get('[data-part="consequence"]').text()).toBe('Old builds cannot be made again.');

    await row('mine').get('input').trigger('change');
    expect(flow.state.included.has('mine')).toBe(true);
    expect(details.find('[data-part="left-out"]').exists()).toBe(false);
  });

  it('leaves unticked whatever else the engine did not select', async () => {
    const { box, reason } = await openList();
    expect(box('unpicked').checked).toBe(false);
    expect(reason('unpicked')).toBe('Left out by the scan. Tick it to clean it too.');
  });

  it('never ticks a "Check first" item, even if the engine says selected', () => {
    flow.setItems([item('mine', MB, { risk: 'user_data', selected: true })]);
    expect(flow.state.included.size).toBe(0);
  });

  it('never talks about plans, in either language', async () => {
    const { wrapper } = await openList();
    expect(wrapper.text()).not.toMatch(/plan|approv/i);
    currentLang.value = 'vi';
    await flushPromises();
    // "plan" and "approve" in Vietnamese, escaped to keep this file English only.
    expect(wrapper.text()).not.toMatch(/k\u1ebf ho\u1ea1ch|ph\u00ea duy\u1ec7t/i);
  });
});
