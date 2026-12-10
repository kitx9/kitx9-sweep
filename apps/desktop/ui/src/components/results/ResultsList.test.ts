import { mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { nextTick } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { ConsumerItem } from '../../api/consumer';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), Channel: class {} }));

import { useCleanFlow } from '../../composables/useCleanFlow';
import { currentLang } from '../../i18n';
import { listGroups } from './listGroups';
import ResultsView from './ResultsView.vue';

const MB = 1_000_000;
const DAY = 86_400_000;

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

// Xcode (600 MB) is bigger than Node.js (200 MB), and Projects (70 MB) is the smallest.
const items = [
  item('alpha', 100 * MB, { title: 'Alpha', last_used_ms: Date.now() - 2 * DAY }),
  item('bravo', 300 * MB, { title: 'Bravo', last_used_ms: Date.now() - 90 * DAY }),
  item('charlie', 200 * MB, { title: 'Charlie', risk: 'user_data', selected: false }),
  item('npm', 200 * MB, { title: 'npm cache', category: 'node' }),
  item('app', 40 * MB, { category: 'project_build', path: '/home/u/code/app/target' }),
  item('young', 30 * MB, {
    category: 'project_build',
    path: '/home/u/code/new/target',
    selected: false,
    plannable: false,
    exclusion: { code: 'min_age', message: 'recent' },
  }),
];

const flow = useCleanFlow();
const mounted: VueWrapper[] = [];

async function openList() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/results', name: 'results', component: ResultsView }],
  });
  await router.push('/results');
  const wrapper = mount(ResultsView, { attachTo: document.body, global: { plugins: [router] } });
  mounted.push(wrapper);

  const rows = () => wrapper.findAll('[data-item-id]').map((r) => r.attributes('data-item-id'));
  const selected = () => wrapper.findAll('[aria-current="true"]')[0]?.attributes('data-item-id');
  const group = (category: string) => wrapper.get(`[data-group="${category}"]`);
  const groupBox = (category: string) =>
    group(category).get('[data-part="group-box"]').element as HTMLInputElement;
  const search = (text: string) => wrapper.get('[data-part="search"]').setValue(text);
  const included = () => [...flow.state.included].sort();
  return { wrapper, rows, selected, group, groupBox, search, included };
}

/** A key pressed with nothing in particular focused, or on `target`. */
async function press(key: string, options: KeyboardEventInit = {}, target: Element = document.body) {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...options });
  target.dispatchEvent(event);
  await nextTick();
  await nextTick();
  return event;
}

beforeEach(() => {
  currentLang.value = 'en';
  flow.reset();
  flow.setItems(items);
  flow.setPhase('results');
});

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount();
  document.body.innerHTML = '';
});

describe('listGroups', () => {
  const ids = (query: string, sort: 'size' | 'name' | 'used') =>
    listGroups(items, query, sort).map((g) => [g.category, g.items.map((i) => i.id)]);

  it('puts Projects first, then the largest group', () => {
    expect(ids('', 'size')).toEqual([
      ['project_build', ['app', 'young']],
      ['xcode', ['bravo', 'charlie', 'alpha']],
      ['node', ['npm']],
    ]);
  });

  it('sorts the rows by name or by how long ago they were used, keeping the group order', () => {
    expect(ids('', 'name')[1]).toEqual(['xcode', ['alpha', 'bravo', 'charlie']]);
    // Longest unused first; no date goes last.
    expect(ids('', 'used')[1]).toEqual(['xcode', ['bravo', 'alpha', 'charlie']]);
  });

  it('searches names, paths and group names, and totals what is left', () => {
    expect(ids('  BRAV ', 'size')).toEqual([['xcode', ['bravo']]]);
    expect(ids('code/new', 'size')).toEqual([['project_build', ['young']]]);
    expect(ids('node.js', 'size')).toEqual([['node', ['npm']]]);
    expect(listGroups(items, 'alpha', 'size')[0]!.bytes).toBe(100 * MB);
  });
});

describe('Results list groups', () => {
  it('shows each group with its total and a box that follows its rows', async () => {
    const { wrapper, group, groupBox } = await openList();
    expect(group('xcode').get('[data-part="group-total"]').text()).toBe('~600 MB');
    // Two of the three Xcode items are ticked.
    expect(groupBox('xcode').indeterminate).toBe(true);
    expect(groupBox('xcode').checked).toBe(false);
    expect(groupBox('node').checked).toBe(true);
    // The locked recent project does not count against its group.
    expect(groupBox('project_build').checked).toBe(true);

    await wrapper.get('[data-item-id="npm"] input').trigger('change');
    expect(groupBox('node').checked).toBe(false);
    expect(groupBox('node').indeterminate).toBe(false);
  });

  it('ticks and unticks a whole group, never the locked rows', async () => {
    const { group, groupBox, included } = await openList();
    const click = (category: string) => group(category).get('[data-part="group-box"]').trigger('change');

    await click('xcode');
    expect(included()).toEqual(['alpha', 'app', 'bravo', 'charlie', 'npm']);
    expect(groupBox('xcode').checked).toBe(true);
    await click('xcode');
    expect(included()).toEqual(['app', 'npm']);

    await click('project_build');
    expect(included()).toEqual(['npm']);
    await click('project_build');
    expect(included()).toEqual(['app', 'npm']);
  });

  it('keeps a recent project disabled', async () => {
    const { wrapper } = await openList();
    expect((wrapper.get('[data-item-id="young"] input').element as HTMLInputElement).disabled).toBe(true);
  });

  it('folds a group, and the arrow keys skip its rows', async () => {
    const { group, selected } = await openList();
    const button = group('project_build').get('[data-part="disclosure"]');
    expect(button.attributes('aria-expanded')).toBe('true');
    await button.trigger('click');
    expect(button.attributes('aria-expanded')).toBe('false');
    expect(group('project_build').find('[data-collapsed="true"]').exists()).toBe(true);

    await press('Escape');
    await press('ArrowDown');
    expect(selected()).toBe('bravo');
  });
});

describe('Results toolbar', () => {
  it('searches, shows folded matches, and says when nothing matches', async () => {
    const { wrapper, rows, group, search } = await openList();
    await group('xcode').get('[data-part="disclosure"]').trigger('click');
    await search('alpha');
    expect(rows()).toEqual(['alpha']);
    expect(group('xcode').find('[data-collapsed="true"]').exists()).toBe(false);

    await search('zzz');
    expect(rows()).toEqual([]);
    expect(wrapper.get('[data-part="no-match"]').text()).toBe('No results match “zzz”.');

    await press('Escape', {}, wrapper.get('[data-part="search"]').element);
    expect(rows()).toHaveLength(items.length);
  });

  it('sorts from the menu', async () => {
    const { wrapper, rows } = await openList();
    expect(rows()).toEqual(['app', 'young', 'bravo', 'charlie', 'alpha', 'npm']);
    expect(wrapper.find('[role="menu"]').exists()).toBe(false);

    await wrapper.get('[data-action="sort"]').trigger('click');
    expect(wrapper.findAll('[role="menuitemradio"]').map((o) => o.text())).toEqual(['Size', 'Name', 'Last used']);
    expect(wrapper.get('[role="menuitemradio"][aria-checked="true"]').text()).toBe('Size');
    await wrapper.get('[data-sort="name"]').trigger('click');

    expect(wrapper.find('[role="menu"]').exists()).toBe(false);
    expect(rows()).toEqual(['app', 'young', 'alpha', 'bravo', 'charlie', 'npm']);
  });

  it('closes the sort menu on Esc without dropping the selection', async () => {
    const { wrapper, selected } = await openList();
    await wrapper.get('[data-action="sort"]').trigger('click');
    await press('Escape', {}, wrapper.get('[role="menu"]').element);
    expect(wrapper.find('[role="menu"]').exists()).toBe(false);
    expect(selected()).toBe('app');
  });
});

describe('Results keyboard', () => {
  it('moves the selection with the arrows and stops at the ends', async () => {
    const { selected } = await openList();
    expect(selected()).toBe('app');
    await press('ArrowUp');
    expect(selected()).toBe('app');
    await press('ArrowDown');
    await press('ArrowDown');
    expect(selected()).toBe('bravo');
    expect(document.activeElement?.getAttribute('data-item-id')).toBe('bravo');
    for (let i = 0; i < 10; i++) await press('ArrowDown');
    expect(selected()).toBe('npm');
  });

  it('ticks the selected row with Space, except a locked one', async () => {
    const { included } = await openList();
    await press(' ');
    expect(included()).not.toContain('app');
    await press(' ');
    expect(included()).toContain('app');
    await press('ArrowDown');
    const before = included();
    await press(' ');
    expect(included()).toEqual(before);
  });

  it('ticks everything that can be cleaned with Cmd+A, and nothing with Cmd+Shift+A', async () => {
    const { included } = await openList();
    const event = await press('a', { metaKey: true });
    expect(event.defaultPrevented).toBe(true);
    expect(included()).toEqual(['alpha', 'app', 'bravo', 'charlie', 'npm']);
    await press('A', { metaKey: true, shiftKey: true });
    expect(included()).toEqual([]);
  });

  it('ticks only the search matches with Cmd+A, and leaves it to the search field while typing', async () => {
    const { wrapper, search, included } = await openList();
    await press('A', { metaKey: true, shiftKey: true });
    await search('bravo');
    const typed = await press('a', { metaKey: true }, wrapper.get('[data-part="search"]').element);
    expect(typed.defaultPrevented).toBe(false);
    expect(included()).toEqual([]);
    await press('a', { metaKey: true });
    expect(included()).toEqual(['bravo']);
  });

  it('clears the search first, then the selection, with Esc', async () => {
    const { wrapper, rows, selected, search } = await openList();
    await search('app');
    await press('Escape');
    expect(rows()).toHaveLength(items.length);
    expect(selected()).toBe('app');
    await press('Escape');
    expect(selected()).toBeUndefined();
    expect(wrapper.get('[data-part="inspector"]').find('[data-part="include"]').exists()).toBe(false);
  });

  it('leaves the keys to the confirm sheet while it is open', async () => {
    const { wrapper, selected, included } = await openList();
    await wrapper.get('[data-item-id="charlie"] input').trigger('change');
    await wrapper.get('[data-action="clean"]').trigger('click');
    const before = included();
    await press('ArrowDown');
    await press('a', { metaKey: true, shiftKey: true });
    expect(selected()).toBe('charlie');
    expect(included()).toEqual(before);
  });

  it('switches views with Cmd+1 and Cmd+2 and focuses search with Cmd+F', async () => {
    const { wrapper } = await openList();
    await press('2', { metaKey: true });
    expect(wrapper.find('[data-part="results-list"]').exists()).toBe(false);
    await press('1', { metaKey: true });
    expect(wrapper.find('[data-part="results-list"]').exists()).toBe(true);
    await press('f', { metaKey: true });
    expect(document.activeElement).toBe(wrapper.get('[data-part="search"]').element);
  });
});
