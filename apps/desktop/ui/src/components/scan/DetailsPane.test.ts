import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import type { LargestInside } from '../../api/inside';
import { applyWindowLook } from '../../composables/useWindowLook';
import { currentLang } from '../../i18n';
import DetailsPane from './DetailsPane.vue';
import type { TreemapNode } from './treemap';

const MB = 1_000_000;
const ARCHIVES = '/Users/u/Library/Developer/Xcode/Archives';

const inside: LargestInside = {
  entries: [
    { path: `${ARCHIVES}/2026-10-12`, name: '2026-10-12', is_dir: true, bytes: 90 * MB },
    { path: `${ARCHIVES}/notes.txt`, name: 'notes.txt', is_dir: false, bytes: 2 * MB },
  ],
  complete: true,
};

/** Answers the pane's commands; `largest` is what "Largest inside" gets. */
function backend(largest: () => Promise<unknown> = () => Promise.resolve(inside)): void {
  vi.mocked(invoke).mockImplementation((command) =>
    command === 'largest_inside' ? largest() : Promise.resolve(true),
  );
}

const asked = (command: string) => vi.mocked(invoke).mock.calls.filter(([c]) => c === command);

/** Waits out the moment before a folder is read, then its answer. */
async function looked(): Promise<void> {
  await vi.advanceTimersByTimeAsync(200);
  await flushPromises();
}

afterEach(() => {
  vi.useRealTimers();
});

beforeEach(() => {
  vi.useFakeTimers();
  currentLang.value = 'en';
  applyWindowLook({ os: 'macos', translucent: false });
  vi.mocked(invoke).mockReset();
  backend();
});

const derived: TreemapNode = {
  id: 'derived',
  label: 'Xcode build files',
  category: 'xcode',
  rule: 'xcode.derived-data',
  risk: 'regenerable',
  sizeBytes: 440 * MB,
  paths: ['~/Library/Developer/Xcode/DerivedData'],
  revealPath: '/Users/u/Library/Developer/Xcode/DerivedData',
  consequence: 'The next Xcode build of each project starts from scratch.',
};

const archives: TreemapNode = {
  id: 'archives',
  label: 'Xcode archives',
  category: 'xcode',
  rule: 'xcode.archives',
  risk: 'user_data',
  risky: true,
  excluded: true,
  sizeBytes: 157 * MB,
  paths: ['~/Library/Developer/Xcode/Archives'],
  revealPath: ARCHIVES,
  note: 'May hold files you want to keep. Tick it once you have checked.',
};

const held: TreemapNode = {
  id: 'held',
  label: 'Xcode device support',
  category: 'xcode',
  risk: 'redownload',
  sizeBytes: 20 * MB,
  locked: true,
  note: 'In use by Xcode. Close it, then scan again.',
};

const xcode: TreemapNode = {
  id: 'group:xcode',
  label: 'Xcode',
  category: 'xcode',
  sizeBytes: 617 * MB,
  children: [derived, archives, held],
};

function include(wrapper: VueWrapper) {
  return wrapper.get('[data-part="include"]');
}

describe('DetailsPane: one item', () => {
  it('names the item and its group, its size, the risk and what removing it costs, in order', () => {
    const w = mount(DetailsPane, { props: { node: derived } });
    expect(w.get('h2').text()).toBe('Xcode build files');
    expect(w.get('[data-part="kind"]').text()).toBe('Xcode');
    expect(w.get('[data-part="size"]').text()).toBe('~440 MB');
    expect(w.get('[data-part="risk-label"]').text()).toBe('Rebuilds itself');
    expect(w.get('[data-part="consequence"]').text()).toBe(
      'The next Xcode build of each project starts from scratch.',
    );
    const html = w.html();
    const order = ['size', 'risk-label', 'consequence', 'facts', 'include'].map((part) =>
      html.indexOf(`data-part="${part}"`),
    );
    expect(order).toEqual([...order].sort((a, b) => a - b));
    expect(w.find('[data-part="group-summary"]').exists()).toBe(false);
  });

  it('lists the path and the rule as facts', () => {
    const w = mount(DetailsPane, { props: { node: derived } });
    const facts = w.get('[data-part="facts"]');
    expect(facts.findAll('dt').map((dt) => dt.text())).toEqual(['Path', 'Rule']);
    expect(facts.findAll('dd').map((dd) => dd.text())).toEqual([
      '~/Library/Developer/Xcode/DerivedData',
      'xcode.derived-data',
    ]);
  });

  it('titles a project build folder by its project, with when it was last used', () => {
    const node: TreemapNode = {
      ...derived,
      label: 'invoice-api · target',
      title: 'invoice-api',
      kind: 'target',
      category: 'project_build',
      rule: 'projects.rust-target',
      lastUsed: '41 days ago',
      project: '~/Developer/invoice-api',
      paths: ['~/Developer/invoice-api/target'],
    };
    const w = mount(DetailsPane, { props: { node } });
    expect(w.get('h2').text()).toBe('invoice-api');
    expect(w.get('[data-part="kind"]').text()).toBe('Projects · target');
    const facts = w.get('[data-part="facts"]');
    expect(facts.findAll('dt').map((dt) => dt.text())).toEqual(['Last used', 'Project', 'Path', 'Rule']);
    expect(facts.findAll('dd').map((dd) => dd.text())).toEqual([
      '41 days ago',
      '~/Developer/invoice-api',
      '~/Developer/invoice-api/target',
      'projects.rust-target',
    ]);
  });

  it('emits toggle with the new state of "Include in clean"', async () => {
    const w = mount(DetailsPane, { props: { node: derived } });
    expect((include(w).element as HTMLInputElement).checked).toBe(true);
    await include(w).setValue(false);
    expect(w.emitted('toggle')).toEqual([['derived', false]]);

    const out = mount(DetailsPane, { props: { node: archives } });
    expect((include(out).element as HTMLInputElement).checked).toBe(false);
    await include(out).setValue(true);
    expect(out.emitted('toggle')).toEqual([['archives', true]]);
  });

  it('says why a "Check first" item is left out, then that it will be asked about', async () => {
    const w = mount(DetailsPane, { props: { node: archives } });
    expect(w.get('[data-part="risk-label"]').text()).toBe('Check first');
    expect(w.get('[data-part="left-out"]').text()).toContain('May hold files you want to keep');
    expect(w.find('[data-part="ask-once"]').exists()).toBe(false);

    await w.setProps({ node: { ...archives, excluded: false, note: undefined } });
    expect(w.find('[data-part="left-out"]').exists()).toBe(false);
    expect(w.get('[data-part="ask-once"]').text()).toBe('You will be asked once before it goes.');
  });

  it('locks an item that cannot be cleaned and says why', () => {
    const w = mount(DetailsPane, { props: { node: held } });
    expect(include(w).attributes('disabled')).toBeDefined();
    expect((include(w).element as HTMLInputElement).checked).toBe(false);
    expect(w.get('[data-part="stays"]').text()).toBe('Not cleaned here');
    expect(w.find('[data-part="risk-label"]').exists()).toBe(false);
    expect(w.get('[data-part="left-out"]').text()).toBe('In use by Xcode. Close it, then scan again.');
  });

  it('marks an item left alone because it was used lately', () => {
    const w = mount(DetailsPane, { props: { node: { ...held, recent: true } } });
    expect(w.get('[data-part="stays"]').text()).toBe('Used recently');
  });

  it('offers "Show in Finder", before "Include in clean"', async () => {
    const w = mount(DetailsPane, { props: { node: derived } });
    await flushPromises();
    const reveal = w.get('[data-action="reveal"]');
    expect(reveal.text()).toBe('Show in Finder');
    const args = { path: derived.revealPath, runId: null };
    expect(invoke).toHaveBeenCalledWith('path_exists', args);
    const html = w.html();
    expect(html.indexOf('data-action="reveal"')).toBeLessThan(html.indexOf('data-part="include"'));
    await reveal.trigger('click');
    expect(invoke).toHaveBeenCalledWith('reveal_path', args);
  });

  it('turns "Show in Finder" off when the path is gone', async () => {
    vi.mocked(invoke).mockResolvedValue(false);
    const w = mount(DetailsPane, { props: { node: derived } });
    await flushPromises();
    expect(w.get('[data-action="reveal"]').attributes('disabled')).toBeDefined();
  });
});

describe('DetailsPane: Largest inside', () => {
  it('lists what a "Check first" folder holds, each with its size and its own reveal', async () => {
    const w = mount(DetailsPane, { props: { node: archives } });
    expect(w.get('[data-part="largest"]').text()).toContain('Looking inside');
    await looked();
    expect(invoke).toHaveBeenCalledWith('largest_inside', { path: ARCHIVES });

    const rows = w.findAll('[data-part="largest-entry"]');
    expect(rows.map((r) => r.get('[data-part="largest-name"]').text())).toEqual(['2026-10-12', 'notes.txt']);
    expect(rows.map((r) => r.get('[data-part="largest-size"]').text())).toEqual(['~90 MB', '~2 MB']);
    expect(w.find('[data-part="largest-partial"]').exists()).toBe(false);

    const reveal = rows[0]!.get('[data-action="reveal"]');
    expect(reveal.attributes('aria-label')).toBe('Show 2026-10-12 in Finder');
    await reveal.trigger('click');
    expect(invoke).toHaveBeenCalledWith('reveal_path', { path: `${ARCHIVES}/2026-10-12`, runId: null });
  });

  it('looks only inside "Check first" items', async () => {
    const w = mount(DetailsPane, { props: { node: derived } });
    await looked();
    expect(w.find('[data-part="largest"]').exists()).toBe(false);
    expect(asked('largest_inside')).toHaveLength(0);
  });

  it('reads nothing for an item the pointer only passes over', async () => {
    const w = mount(DetailsPane, { props: { node: archives } });
    await vi.advanceTimersByTimeAsync(50);
    await w.setProps({ node: derived });
    await looked();
    expect(asked('largest_inside')).toHaveLength(0);
  });

  it('reads again for another item, and drops a late answer for the one before', async () => {
    let answer!: (value: LargestInside) => void;
    backend(() => new Promise((resolve) => (answer = resolve)));
    const w = mount(DetailsPane, { props: { node: archives } });
    await looked();
    const late = answer;

    backend();
    await w.setProps({ node: { ...archives, id: 'other', revealPath: '/Users/u/Downloads/old' } });
    await looked();
    late({ entries: [{ path: '/stale', name: 'stale', is_dir: false, bytes: 1 }], complete: true });
    await flushPromises();

    expect(asked('largest_inside')).toHaveLength(2);
    expect(w.text()).not.toContain('stale');
    expect(w.findAll('[data-part="largest-entry"]')).toHaveLength(2);
  });

  it('says when the sizes are only "at least"', async () => {
    backend(() => Promise.resolve({ ...inside, complete: false }));
    const w = mount(DetailsPane, { props: { node: archives } });
    await looked();
    expect(w.get('[data-part="largest-partial"]').text()).toContain('at least');
  });

  it('shows no list for a single file or an empty folder', async () => {
    backend(() => Promise.resolve({ entries: [], complete: true }));
    const w = mount(DetailsPane, { props: { node: archives } });
    await looked();
    expect(w.find('[data-part="largest"]').exists()).toBe(false);
  });

  it('says so when the folder cannot be read', async () => {
    backend(() => Promise.reject({ code: 'permission_denied' }));
    const w = mount(DetailsPane, { props: { node: archives } });
    await looked();
    expect(w.get('[data-part="largest-failed"]').text()).toBe('Could not look inside this folder.');
  });
});

describe('DetailsPane: a group', () => {
  it('sums the group up: how much is ticked, and what comes back', () => {
    const w = mount(DetailsPane, { props: { node: xcode } });
    expect(w.get('h2').text()).toBe('Xcode');
    expect(w.get('[data-part="kind"]').text()).toBe('3 items');
    expect(w.get('[data-part="size"]').text()).toBe('~617 MB');
    expect(w.get('[data-part="group-included"]').text()).toBe('~440 MB selected · 1 of 3 items');
    const rows = w.findAll('[data-part="breakdown"] li');
    expect(rows.map((r) => r.attributes('data-row'))).toEqual(['regenerable', 'user_data', 'locked']);
    expect(rows[1]!.text()).toContain('Check first');
    expect(rows[1]!.text()).toContain('~157 MB');
    expect(rows[2]!.text()).toContain('Not cleaned here');
    // One item is ticked and one that could be is not.
    expect((include(w).element as HTMLInputElement).indeterminate).toBe(true);
  });

  it('has no facts, no reveal and no list of its own', async () => {
    const w = mount(DetailsPane, { props: { node: xcode } });
    await flushPromises();
    expect(w.find('[data-part="facts"]').exists()).toBe(false);
    expect(w.find('[data-action="reveal"]').exists()).toBe(false);
    expect(w.find('[data-part="largest"]').exists()).toBe(false);
  });

  it('sums up a group of a single item too', () => {
    const w = mount(DetailsPane, { props: { node: { ...xcode, children: [derived] } } });
    expect(w.get('[data-part="kind"]').text()).toBe('1 item');
    expect(w.get('[data-part="group-included"]').text()).toBe('~440 MB selected · 1 of 1 items');
    expect(w.find('[data-action="look-inside"]').exists()).toBe(false);
  });

  it('says when nothing in the group is ticked', () => {
    const node = { ...xcode, children: [archives, held] };
    const w = mount(DetailsPane, { props: { node } });
    expect(w.get('[data-part="group-included"]').text()).toBe('Nothing selected');
  });

  it('opens from "Look inside" and ticks everything in it at once', async () => {
    const w = mount(DetailsPane, { props: { node: xcode } });
    await w.get('[data-action="look-inside"]').trigger('click');
    expect(w.emitted('open')).toEqual([['group:xcode']]);
    await include(w).setValue(false);
    expect(w.emitted('toggle')).toEqual([['group:xcode', false]]);
  });
});

describe('DetailsPane: nothing inspected', () => {
  it('says what to do, in both languages', async () => {
    const w = mount(DetailsPane, { props: { node: null } });
    expect(w.text()).toBe('Select an item to see what it is and what happens if it goes.');
    expect(w.attributes('aria-label')).toBe('Details');
    expect(w.find('[data-part="include"]').exists()).toBe(false);
    currentLang.value = 'vi';
    await flushPromises();
    expect(w.text()).not.toContain('Select an item');
  });
});
