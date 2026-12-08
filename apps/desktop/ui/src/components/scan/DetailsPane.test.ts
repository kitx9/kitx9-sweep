import { mount, type VueWrapper } from '@vue/test-utils';
import { beforeEach, describe, expect, it } from 'vitest';
import { currentLang } from '../../i18n';
import DetailsPane from './DetailsPane.vue';
import type { TreemapNode } from './treemap';

const MB = 1_000_000;

beforeEach(() => {
  currentLang.value = 'en';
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

  it('locks a node that needs a command in Terminal', () => {
    const w = mount(DetailsPane, {
      props: { node: { id: 'store', label: 'Package store', sizeBytes: 10, needsTerminal: true } },
    });
    const box = w.get('[data-part="include"]');
    expect(box.attributes('disabled')).toBeDefined();
    expect((box.element as HTMLInputElement).checked).toBe(false);
    expect(w.get('[data-part="needs-terminal"]').text()).toContain('Settings > Advanced');
  });

});
