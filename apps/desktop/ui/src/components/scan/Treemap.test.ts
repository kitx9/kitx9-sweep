import { mount, type VueWrapper } from '@vue/test-utils';
import { beforeEach, describe, expect, it } from 'vitest';
import { currentLang } from '../../i18n';
import Treemap from './Treemap.vue';
import type { TreemapNode } from './treemap';

const MB = 1_000_000;

beforeEach(() => {
  currentLang.value = 'en';
});

function item(id: string, label: string, sizeBytes: number, extra: Partial<TreemapNode> = {}) {
  return { id, label, sizeBytes, paths: [`~/${id}`], ...extra };
}

/** The sample scan of the design prototype. */
const nodes: TreemapNode[] = [
  {
    id: 'xcode',
    label: 'Xcode',
    sizeBytes: 597 * MB,
    colorToken: 'blue',
    children: [
      item('derived', 'DerivedData', 440 * MB, { colorToken: 'blue' }),
      item('archives', 'Archives', 157 * MB, { colorToken: 'purple', risky: true, excluded: true }),
    ],
  },
  item('node', 'Node.js', 189 * MB, { colorToken: 'orange' }),
  {
    id: 'rust',
    label: 'Rust',
    sizeBytes: 189 * MB,
    colorToken: 'pink',
    children: [item('cache', 'registry/cache', 126 * MB), item('src', 'registry/src', 63 * MB)],
  },
  item('python', 'Python', 63 * MB, { colorToken: 'teal', excluded: true }),
  item('logs', 'Logs', 2 * MB, { colorToken: 'gray' }),
];

type MapProps = { nodes?: TreemapNode[]; selectedId?: string | null; openId?: string | null };

/** The map as a page uses it: the open group is bound with `v-model:open-id`. */
function mountMap(props: MapProps = {}) {
  const wrapper = mount(Treemap, {
    props: {
      nodes,
      selectedId: null,
      openId: null,
      ...props,
      'onUpdate:openId': (id: string | null) => wrapper.setProps({ openId: id }),
    },
  });
  return wrapper;
}

function block(wrapper: VueWrapper, id: string) {
  return wrapper.get(`[data-block="${id}"] button`);
}

/** How far a block is faded: included, partly, or excluded. */
function fade(wrapper: VueWrapper, id: string): string | undefined {
  return block(wrapper, id).attributes('data-fade');
}

/** The blocks of the level, in the order the map lays them out. */
function blockIds(wrapper: VueWrapper): string[] {
  return wrapper.findAll('[data-block]').map((cell) => cell.attributes('data-block') ?? '');
}

function crumbs(wrapper: VueWrapper): string[] {
  return wrapper.findAll('nav button').map((crumb) => crumb.text());
}

describe('Treemap', () => {
  it('lays groups first and labels blocks with their ~ size', () => {
    const w = mountMap();
    expect(blockIds(w)).toEqual(['xcode', 'rust', 'node', 'python', 'logs']);
    expect(block(w, 'xcode').text()).toContain('~597 MB');
    expect(block(w, 'xcode').text()).toContain('2 items · Double-click to open');
    // A tiny item gets a bigger block, but its label keeps the real size.
    expect(block(w, 'logs').text()).toContain('~2 MB');
    expect(block(w, 'node').text()).toContain('~/node');
  });

  it('emits inspect with the id of the block that was clicked', async () => {
    const w = mountMap();
    await block(w, 'logs').trigger('click');
    expect(w.emitted('inspect')).toEqual([['logs']]);
  });

  it('marks the selected block', () => {
    const w = mountMap({ selectedId: 'node' });
    expect(block(w, 'node').attributes('aria-pressed')).toBe('true');
    expect(block(w, 'xcode').attributes('aria-pressed')).toBe('false');
  });

  it('fades a block by how much of it is left out', () => {
    const w = mountMap();
    expect(fade(w, 'node')).toBe('included');
    // One of the two Xcode folders is left out.
    expect(fade(w, 'xcode')).toBe('partly');
    expect(fade(w, 'python')).toBe('excluded');
    expect(block(w, 'python').attributes('aria-label')).toBe('Python, ~63 MB, left out');
  });

  it('fades a group only when all of it is left out, unless it says so itself', () => {
    const group = (extra: Partial<TreemapNode>): TreemapNode => ({
      id: 'g',
      label: 'G',
      sizeBytes: 2,
      children: [item('a', 'A', 1, { excluded: true }), item('b', 'B', 1, { excluded: true })],
      ...extra,
    });
    expect(fade(mountMap({ nodes: [group({})] }), 'g')).toBe('excluded');
    expect(fade(mountMap({ nodes: [group({ excluded: false })] }), 'g')).toBe('included');
    const oneLeftOut = [item('a', 'A', 1, { excluded: true }), item('b', 'B', 1)];
    expect(fade(mountMap({ nodes: [group({ children: oneLeftOut })] }), 'g')).toBe('partly');
  });

  it('opens a group on a double-click and inspects its largest block', async () => {
    const w = mountMap();
    await block(w, 'xcode').trigger('dblclick');
    expect(w.emitted('open')).toEqual([['xcode']]);
    expect(w.emitted('update:openId')).toEqual([['xcode']]);
    expect(blockIds(w)).toEqual(['derived', 'archives']);
    expect(w.emitted('inspect')?.at(-1)).toEqual(['derived']);
    expect(crumbs(w)).toEqual(['All found · ~1.04 GB', 'Xcode']);
    expect(w.get('[data-part="crumb-root"]').attributes('aria-current')).toBeUndefined();
    expect(w.get('[data-part="crumb"]').attributes('aria-current')).toBe('true');
  });

  it('opens a group on Enter, and only inspects an item', async () => {
    const w = mountMap();
    await block(w, 'rust').trigger('keydown', { key: 'Enter' });
    // Enter inspects the group itself, then the map moves in and inspects its largest block.
    expect(w.emitted('inspect')).toEqual([['rust'], ['cache']]);
    expect(w.emitted('open')).toEqual([['rust']]);
    expect(blockIds(w)).toEqual(['cache', 'src']);

    const itemMap = mountMap();
    await block(itemMap, 'node').trigger('keydown', { key: 'Enter' });
    expect(itemMap.emitted('inspect')).toEqual([['node']]);
    expect(itemMap.emitted('open')).toBeUndefined();
    expect(blockIds(itemMap)).toContain('xcode');
  });

  it('does not open an item on a double-click', async () => {
    const w = mountMap();
    await block(w, 'python').trigger('dblclick');
    expect(w.emitted('open')).toBeUndefined();
    expect(w.emitted('update:openId')).toBeUndefined();
  });

  it('goes back up from the breadcrumb and inspects the group again', async () => {
    const w = mountMap({ openId: 'xcode' });
    await w.get('[data-part="crumb-root"]').trigger('click');
    expect(w.emitted('update:openId')).toEqual([[null]]);
    expect(blockIds(w)).toEqual(['xcode', 'rust', 'node', 'python', 'logs']);
    expect(w.emitted('inspect')).toEqual([['xcode']]);
    expect(crumbs(w)).toEqual(['All found · ~1.04 GB']);
  });

  it('names every open group in the breadcrumb', async () => {
    const nested: TreemapNode[] = [
      {
        id: 'xcode',
        label: 'Xcode',
        sizeBytes: 597 * MB,
        children: [
          item('derived', 'DerivedData', 440 * MB),
          {
            id: 'archives',
            label: 'Archives',
            sizeBytes: 157 * MB,
            children: [item('old', '2025', 100 * MB), item('new', '2026', 57 * MB)],
          },
        ],
      },
      item('node', 'Node.js', 189 * MB),
    ];
    const w = mountMap({ nodes: nested, openId: 'archives' });
    expect(crumbs(w)).toEqual(['All found · ~786 MB', 'Xcode', 'Archives']);
    expect(blockIds(w)).toEqual(['old', 'new']);
    expect(w.get('[data-part="hint"]').text()).toBe('Click a block to see it. Faded means left out.');
    // Jumping straight to the top inspects the group the map came down through.
    await w.get('[data-part="crumb-root"]').trigger('click');
    expect(w.emitted('inspect')).toEqual([['xcode']]);
  });

  it('follows a group opened from outside', async () => {
    const w = mountMap();
    expect(w.emitted('inspect')).toBeUndefined();
    await w.setProps({ openId: 'rust' });
    expect(blockIds(w)).toEqual(['cache', 'src']);
    expect(w.get('[data-part="crumb"]').text()).toBe('Rust');
    expect(w.emitted('inspect')).toEqual([['cache']]);
  });

  it('opens a group on its own when no open-id is bound', async () => {
    const w = mount(Treemap, { props: { nodes } });
    await block(w, 'xcode').trigger('dblclick');
    expect(blockIds(w)).toEqual(['derived', 'archives']);
    expect(w.emitted('update:openId')).toEqual([['xcode']]);
  });

  it('shows the top level again when the open group is gone', async () => {
    const w = mountMap({ openId: 'xcode' });
    await w.setProps({ nodes: nodes.filter((node) => node.id !== 'xcode') });
    expect(blockIds(w)).toEqual(['rust', 'node', 'python', 'logs']);
    expect(crumbs(w)).toEqual(['All found · ~443 MB']);
  });
});
