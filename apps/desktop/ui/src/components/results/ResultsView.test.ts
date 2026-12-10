import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { ConsumerItem } from '../../api/consumer';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), Channel: class {} }));

import { invoke } from '@tauri-apps/api/core';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { currentLang } from '../../i18n';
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
  item('archives', 157 * MB, { rule: 'xcode.archives', risk: 'user_data', title: 'Xcode archives' }),
  item('device-support', 12 * MB, { plannable: false, exclusion: { code: 'held', message: 'Held by Xcode' } }),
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
const mounted: VueWrapper[] = [];

async function openView(slots: Record<string, string> = {}) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { render: () => null } },
      { path: '/results', component: ResultsView },
      { path: '/cleaned', component: { render: () => null } },
    ],
  });
  await router.push('/results');
  const wrapper = mount(ResultsView, { attachTo: document.body, global: { plugins: [router] }, slots });
  mounted.push(wrapper);
  return { wrapper, router };
}

async function showList(wrapper: VueWrapper) {
  await wrapper.get('[data-value="list"]').trigger('click');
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
  it('names the total found and switches between the map slot and the list', async () => {
    const { wrapper } = await openView({ map: '<div data-slot="map">Space map</div>' });
    expect(wrapper.get('h1').text()).toBe('We found ~798 MB to clean');
    expect(wrapper.find('[data-slot="map"]').exists()).toBe(true);
    expect(wrapper.find('[data-part="results-list"]').exists()).toBe(false);

    await wrapper.get('[data-value="list"]').trigger('click');
    expect(wrapper.find('[data-slot="map"]').exists()).toBe(false);
    const groups = wrapper.findAll('[data-part="results-list"] [data-group]');
    expect(groups.map((g) => g.attributes('data-group'))).toEqual(['xcode', 'node']);
    expect(groups[0]!.get('h2').text()).toBe('Xcode');
  });

  it('names rows by their title, marks Check first items and locks items the engine will not plan', async () => {
    const { wrapper } = await openView();
    await showList(wrapper);
    const row = (id: string) => wrapper.get(`[data-item-id="${id}"]`);

    expect(row('derived-data').get('label').text()).toBe('Xcode build files');
    expect(row('derived-data').get('[data-testid="consequence"]').text()).toBe(
      'The next Xcode build of each project starts from scratch.',
    );
    // Sizes from the scan keep their ~.
    expect(row('derived-data').text()).toContain('~440 MB');
    // No title from the backend: the rule in words, never the rule id.
    expect(row('npm-cache').get('label').text()).toBe('Npm cache');
    expect(wrapper.text()).not.toContain('node.npm-cache');

    expect(row('archives').get('[data-testid="check-first"]').text()).toBe('Check first');
    expect(row('derived-data').find('[data-testid="check-first"]').exists()).toBe(false);

    // Every row says, in a few words, whether the item comes back.
    const label = row('derived-data').get('[data-testid="risk-label"]');
    expect(label.text()).toBe('Rebuilds itself');
    expect(label.find('svg').exists()).toBe(true);

    expect(row('device-support').get('input').attributes('disabled')).toBeDefined();
    expect(row('device-support').get('[data-testid="exclusion"]').text()).toBe('Held by Xcode');
  });

  it('shows the path of a row on request', async () => {
    const { wrapper } = await openView();
    await showList(wrapper);
    const row = wrapper.get('[data-item-id="derived-data"]');
    const toggle = row.get('button[aria-expanded]');
    expect(row.get('ul').isVisible()).toBe(false);
    expect(toggle.attributes('aria-label')).toBe('Show the path of Xcode build files');

    await toggle.trigger('click');
    expect(row.get('ul').isVisible()).toBe(true);
    expect(row.get('ul').text()).toBe('/Users/u/Library/derived-data');
    expect(toggle.attributes('aria-expanded')).toBe('true');
  });

  it('updates the Clean bar as rows are ticked', async () => {
    const { wrapper } = await openView();
    const summary = () => wrapper.get('[data-part="clean-bar"] [data-part="summary"]').text();
    // Plannable, non-risky items start ticked; the Check first and the locked item do not.
    expect(summary()).toBe('~629 MB selected · 2 items');
    const clean = wrapper.get('[data-action="clean"]');

    await showList(wrapper);
    await wrapper.get('[data-item-id="derived-data"] input').setValue(false);
    expect(summary()).toBe('~189 MB selected · 1 item');

    await wrapper.get('[data-item-id="archives"] input').setValue(true);
    expect(summary()).toBe('~346 MB selected · 2 items');

    await wrapper.get('[data-item-id="npm-cache"] input').setValue(false);
    await wrapper.get('[data-item-id="archives"] input').setValue(false);
    expect(summary()).toBe('Nothing selected');
    expect(clean.attributes('disabled')).toBeDefined();
  });

  it('cleans a safe-only selection at once, with no sheet, and opens the Cleaned screen', async () => {
    vi.mocked(invoke).mockResolvedValue(cleanResult);
    const { wrapper, router } = await openView();
    await wrapper.get('[data-action="clean"]').trigger('click');
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
    await flushPromises();

    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith('clean_selected', {
      itemIds: ['derived-data', 'npm-cache'],
      confirmedCheckFirst: false,
    });
    expect(flow.state.result).toEqual(cleanResult);
    expect(flow.state.phase).toBe('cleaned');
    expect(flow.state.undoBanner).toBe(true);
    expect(router.currentRoute.value.path).toBe('/cleaned');
  });

  it('shows the cleaning state while the items move to the Trash', async () => {
    let finish!: (value: typeof cleanResult) => void;
    vi.mocked(invoke).mockReturnValue(new Promise<typeof cleanResult>((resolve) => (finish = resolve)));
    const { wrapper } = await openView();
    await wrapper.get('[data-action="clean"]').trigger('click');
    expect(wrapper.get('[data-part="cleaning"]').text()).toBe('Moving to Trash…');
    expect(wrapper.get('[data-action="clean"]').attributes('disabled')).toBeDefined();

    finish(cleanResult);
    await flushPromises();
    expect(wrapper.find('[data-part="cleaning"]').exists()).toBe(false);
  });

  it('locks an item that needs a command in Terminal and never sends it to the clean', async () => {
    vi.mocked(invoke).mockResolvedValue(cleanResult);
    flow.setItems(items.map((i) => (i.id === 'npm-cache' ? { ...i, needs_terminal: true } : i)));
    const { wrapper } = await openView();
    await showList(wrapper);
    const row = wrapper.get('[data-item-id="npm-cache"]');
    const box = row.get('input');
    expect(box.attributes('disabled')).toBeDefined();
    expect((box.element as HTMLInputElement).checked).toBe(false);
    expect(row.get('[data-testid="exclusion"]').text()).toBe(
      'Needs a command in Terminal, so it is not cleaned here.',
    );
    // The map toggles through the flow, not the row's box.
    flow.setIncluded('npm-cache', true);
    expect(flow.state.included.has('npm-cache')).toBe(false);

    await wrapper.get('[data-action="clean"]').trigger('click');
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('clean_selected', {
      itemIds: ['derived-data'],
      confirmedCheckFirst: false,
    });
  });

  it('asks once for a selection with a Check first item, listing only those, and passes consent', async () => {
    vi.mocked(invoke).mockResolvedValue(cleanResult);
    const { wrapper, router } = await openView();
    await showList(wrapper);
    await wrapper.get('[data-item-id="archives"] input').setValue(true);
    await wrapper.get('[data-action="clean"]').trigger('click');

    const dialog = wrapper.get('[role="dialog"]');
    expect(dialog.get('h2').text()).toBe('Check these before they go to Trash');
    expect(dialog.findAll('[data-testid="check-first"] li').map((li) => li.text())).toEqual([
      'Xcode archives~157 MB',
    ]);
    // No extra tick and no code: Cancel and Move to Trash only.
    expect(dialog.find('input').exists()).toBe(false);
    expect(dialog.findAll('button').map((b) => b.text())).toEqual(['Cancel', 'Move to Trash']);
    expect(invoke).not.toHaveBeenCalled();

    await dialog.get('[data-action="confirm"]').trigger('click');
    await flushPromises();

    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith('clean_selected', {
      itemIds: ['derived-data', 'npm-cache', 'archives'],
      confirmedCheckFirst: true,
    });
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
    expect(router.currentRoute.value.path).toBe('/cleaned');
  });

  it('cancelling the Check first sheet cleans nothing', async () => {
    const { wrapper } = await openView();
    await showList(wrapper);
    await wrapper.get('[data-item-id="archives"] input').setValue(true);
    await wrapper.get('[data-action="clean"]').trigger('click');
    await wrapper.get('[role="dialog"] [data-action="cancel"]').trigger('click');
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
    expect(invoke).not.toHaveBeenCalled();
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
    flow.setItems([
      ...items,
      project('old', '/home/u/code/invoice-api/target', 41),
      project('fresh', '/home/u/code/photo-sorter/node_modules', 3, { selected: false, risk: 'redownload' }),
    ]);
  });

  it('lists a Projects group first, one row per build folder', async () => {
    const { wrapper } = await openView();
    await showList(wrapper);
    const group = wrapper.findAll('[data-part="results-list"] [data-group]')[0]!;
    expect(group.attributes('data-group')).toBe('project_build');
    expect(group.get('h2').text()).toBe('Projects');
    expect(group.get('header').text()).toContain('2 build folders');

    const row = wrapper.get('[data-item-id="old"]');
    expect(row.get('[data-testid="project-name"]').text()).toBe('invoice-api');
    expect(row.get('[data-testid="project-kind"]').text()).toBe('target');
    expect(row.get('[data-testid="project-line"]').text()).toBe('/home/u/code/invoice-api · Last used 41 days ago');
  });

  it('leaves a recent project unticked with the reason, and lets the user tick it', async () => {
    const { wrapper } = await openView();
    await showList(wrapper);
    const row = wrapper.get('[data-item-id="fresh"]');
    const box = row.get('input[type="checkbox"]');
    expect((box.element as HTMLInputElement).checked).toBe(false);
    expect((box.element as HTMLInputElement).disabled).toBe(false);
    expect(row.get('[data-testid="recent-project"]').text()).toBe('Used 3 days ago. Recent projects are left out.');

    await box.trigger('change');
    expect(flow.state.included.has('fresh')).toBe(true);
    expect(row.find('[data-testid="recent-project"]').exists()).toBe(false);
    expect(row.get('[data-testid="project-line"]').text()).toContain('Last used 3 days ago');
  });

  it('says it in Vietnamese', async () => {
    currentLang.value = 'vi';
    const { wrapper } = await openView();
    await showList(wrapper);
    expect(wrapper.get('[data-group="project_build"] h2').text()).toBe('Dự án');
    expect(wrapper.get('[data-item-id="old"] [data-testid="project-line"]').text()).toContain(
      'Dùng lần cuối 41 ngày trước',
    );
  });
});
