import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { applyWindowLook } from '../../composables/useWindowLook';
import { currentLang } from '../../i18n';
import DetailsPane from './DetailsPane.vue';
import type { TreemapNode } from './treemap';

const MB = 1_000_000;

beforeEach(() => {
  currentLang.value = 'en';
  applyWindowLook({ os: 'macos', translucent: false });
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockResolvedValue(true);
});

const derived: TreemapNode = {
  id: 'derived',
  label: 'Xcode build files',
  sizeBytes: 440 * MB,
  paths: ['~/Library/Developer/Xcode/DerivedData'],
  consequence: 'The next Xcode build of each project starts from scratch.',
};

const archives: TreemapNode = {
  id: 'archives',
  label: 'Xcode archives',
  sizeBytes: 157 * MB,
  paths: ['~/Library/Developer/Xcode/Archives'],
  risky: true,
  excluded: true,
};

const xcode: TreemapNode = {
  id: 'xcode',
  label: 'Xcode',
  sizeBytes: 597 * MB,
  children: [derived, archives],
};

function include(wrapper: VueWrapper) {
  return wrapper.get('[data-part="include"]');
}

describe('DetailsPane', () => {
  it('names the item, its size, what is in it and what removing it costs', () => {
    const w = mount(DetailsPane, { props: { node: derived } });
    expect(w.get('h2').text()).toBe('Xcode build files');
    expect(w.get('[data-part="size"]').text()).toBe('~440 MB');
    expect(w.get('header').text()).toContain('1 item');
    expect(w.get('[data-part="consequence"]').text()).toBe(
      'The next Xcode build of each project starts from scratch.',
    );
    expect(w.get('[data-part="paths"]').text()).toBe('~/Library/Developer/Xcode/DerivedData');
    expect(w.find('[data-part="check-first"]').exists()).toBe(false);
    expect(w.find('button').exists()).toBe(false);
  });

  it('keeps a long path list folded until asked', async () => {
    const many: TreemapNode = {
      ...derived,
      paths: ['~/a', '~/b', '~/c', '~/d', '~/e'],
    };
    const w = mount(DetailsPane, { props: { node: many } });
    const toggle = w.get('[data-part="paths-toggle"]');
    const [shown, folded] = w.findAll('[data-part="paths"]');
    expect(shown!.findAll('li').map((li) => li.text())).toEqual(['~/a', '~/b', '~/c']);
    // The rest stay in the document, hidden until asked for.
    expect(folded!.attributes('style')).toContain('display: none');
    expect(toggle.text()).toBe('Show 2 more paths');
    expect(toggle.attributes('aria-expanded')).toBe('false');

    await toggle.trigger('click');
    expect(folded!.isVisible()).toBe(true);
    expect(folded!.findAll('li').map((li) => li.text())).toEqual(['~/d', '~/e']);
    expect(toggle.text()).toBe('Show less');
    expect(toggle.attributes('aria-expanded')).toBe('true');

    // The next item starts folded again.
    await w.setProps({ node: { ...many, id: 'other' } });
    expect(toggle.text()).toBe('Show 2 more paths');
    expect(folded!.attributes('style')).toContain('display: none');
  });

  it('emits toggle with the new state of "Include in clean"', async () => {
    const w = mount(DetailsPane, { props: { node: derived } });
    expect((include(w).element as HTMLInputElement).checked).toBe(true);
    expect((include(w).element as HTMLInputElement).indeterminate).toBe(false);
    await include(w).setValue(false);
    expect(w.emitted('toggle')).toEqual([['derived', false]]);

    const out = mount(DetailsPane, { props: { node: archives } });
    expect((include(out).element as HTMLInputElement).checked).toBe(false);
    await include(out).setValue(true);
    expect(out.emitted('toggle')).toEqual([['archives', true]]);
  });

  it('marks a risky item "Check first"', () => {
    const w = mount(DetailsPane, { props: { node: archives } });
    expect(w.get('[data-part="check-first"]').text()).toBe('Check first');
  });

  it('shows a group as its items add up, and opens it from "Look inside"', async () => {
    const w = mount(DetailsPane, { props: { node: xcode } });
    expect(w.get('header').text()).toContain('2 items');
    expect(w.get('[data-part="size"]').text()).toBe('~597 MB');
    // One folder is in the clean and the risky one is not.
    expect((include(w).element as HTMLInputElement).indeterminate).toBe(true);
    expect((include(w).element as HTMLInputElement).checked).toBe(true);
    expect(w.get('[data-part="check-first"]').text()).toBe('Check first');
    expect(w.findAll('[data-part="paths"] li').map((li) => li.text())).toEqual([
      '~/Library/Developer/Xcode/DerivedData',
      '~/Library/Developer/Xcode/Archives',
    ]);

    const inside = w.findAll('button').find((b) => b.text() === 'Look inside');
    await inside!.trigger('click');
    expect(w.emitted('open')).toEqual([['xcode']]);
    // Ticking the group ticks everything in it.
    await include(w).setValue(false);
    expect(w.emitted('toggle')).toEqual([['xcode', false]]);
  });

  it('says what to do before anything is inspected', () => {
    const w = mount(DetailsPane, { props: { node: null } });
    expect(w.text()).toBe('Click a block in the map to see what it is.');
    expect(w.attributes('aria-label')).toBe('Details');
  });

  it('locks a node that cannot be cleaned and says why', () => {
    const node: TreemapNode = {
      id: 'store',
      label: 'Package store',
      sizeBytes: 10,
      locked: true,
      note: 'Needs a command in Terminal, so it is not cleaned here.',
    };
    const w = mount(DetailsPane, { props: { node } });
    const box = w.get('[data-part="include"]');
    expect(box.attributes('disabled')).toBeDefined();
    expect((box.element as HTMLInputElement).checked).toBe(false);
    expect(w.get('[data-part="left-out"]').text()).toContain('not cleaned here');
  });

  it('shows the facts of a project build folder in place of the path list', () => {
    const node: TreemapNode = {
      ...derived,
      paths: ['~/Developer/invoice-api/target'],
      project: { folder: '~/Developer/invoice-api', lastUsed: '41 days ago' },
    };
    const w = mount(DetailsPane, { props: { node } });
    const facts = w.get('[data-part="facts"]');
    expect(facts.findAll('dt').map((dt) => dt.text())).toEqual(['Last used', 'Project', 'Path']);
    expect(facts.findAll('dd').map((dd) => dd.text())).toEqual([
      '41 days ago',
      '~/Developer/invoice-api',
      '~/Developer/invoice-api/target',
    ]);
    expect(w.find('[data-part="paths"]').exists()).toBe(false);
  });

  it('leaves out "Last used" when the scan did not record it', () => {
    const node: TreemapNode = { ...derived, project: { folder: '~/code/app', lastUsed: null } };
    const w = mount(DetailsPane, { props: { node } });
    expect(w.findAll('[data-part="facts"] dt').map((dt) => dt.text())).toEqual(['Project', 'Path']);
  });

  it('says if it comes back, above what removing it costs', () => {
    const node: TreemapNode = { ...derived, risk: 'regenerable', revealPath: '/Users/u/Library/D' };
    const w = mount(DetailsPane, { props: { node } });
    expect(w.get('[data-part="risk-label"]').text()).toBe('Rebuilds itself');
    const html = w.html();
    expect(html.indexOf('data-part="size"')).toBeLessThan(html.indexOf('data-part="risk-label"'));
    expect(html.indexOf('data-part="risk-label"')).toBeLessThan(
      html.indexOf('data-part="consequence"'),
    );
  });

  it('shows the Check first pill for user data, and no second badge by the checkbox', () => {
    const node: TreemapNode = { ...archives, risk: 'user_data' };
    const w = mount(DetailsPane, { props: { node } });
    expect(w.get('[data-part="risk-label"]').text()).toBe('Check first');
    expect(w.find('[data-part="check-first"]').exists()).toBe(false);
  });

  it('offers "Show in Finder" for one item, before "Include in clean"', async () => {
    const node: TreemapNode = { ...derived, risk: 'regenerable', revealPath: '/Users/u/Library/D' };
    const w = mount(DetailsPane, { props: { node } });
    await flushPromises();
    const reveal = w.get('[data-action="reveal"]');
    expect(reveal.text()).toBe('Show in Finder');
    expect(invoke).toHaveBeenCalledWith('path_exists', {
      path: '/Users/u/Library/D',
      runId: null,
    });
    const html = w.html();
    expect(html.indexOf('data-action="reveal"')).toBeLessThan(html.indexOf('data-part="include"'));
    await reveal.trigger('click');
    expect(invoke).toHaveBeenCalledWith('reveal_path', {
      path: '/Users/u/Library/D',
      runId: null,
    });
  });

  it('turns "Show in Finder" off when the path is gone', async () => {
    vi.mocked(invoke).mockResolvedValue(false);
    const w = mount(DetailsPane, { props: { node: { ...derived, revealPath: '/gone' } } });
    await flushPromises();
    expect(w.get('[data-action="reveal"]').attributes('disabled')).toBeDefined();
  });

  it('shows no label and no reveal button for a group', () => {
    const w = mount(DetailsPane, { props: { node: xcode } });
    expect(w.find('[data-part="risk-label"]').exists()).toBe(false);
    expect(w.find('[data-action="reveal"]').exists()).toBe(false);
  });
});