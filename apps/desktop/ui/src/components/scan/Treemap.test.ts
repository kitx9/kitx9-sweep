import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { beforeEach, describe, expect, it } from 'vitest';
import { currentLang } from '../../i18n';
import Treemap from './Treemap.vue';
import type { TreemapNode } from './treemap';
import { layoutMap } from './treemapLayout';

const MB = 1_000_000;

beforeEach(() => {
  currentLang.value = 'en';
});

function item(id: string, label: string, sizeBytes: number, extra: Partial<TreemapNode> = {}) {
  return { id, label, sizeBytes, paths: [`~/${id}`], ...extra };
}

function group(id: string, label: string, children: TreemapNode[], extra: Partial<TreemapNode> = {}): TreemapNode {
  return { id, label, sizeBytes: children.reduce((sum, child) => sum + child.sizeBytes, 0), children, ...extra };
}

const nodes: TreemapNode[] = [
  group(
    'xcode',
    'Xcode',
    [item('derived', 'DerivedData', 440 * MB), item('archives', 'Archives', 157 * MB, { excluded: true })],
    { colorToken: 'blue' },
  ),
  group('rust', 'Rust', [item('cache', 'registry/cache', 126 * MB), item('src', 'registry/src', 63 * MB)], {
    colorToken: 'orange',
  }),
  group('logs', 'Logs', [item('reports', 'Old reports', 2 * MB, { locked: true })]),
];

type MapProps = { nodes?: TreemapNode[]; selectedId?: string | null; openId?: string | null };

/** The map as a page uses it: the open group and the selection are bound. */
function mountMap(props: MapProps = {}) {
  const wrapper = mount(Treemap, {
    attachTo: document.body,
    props: {
      nodes,
      selectedId: null,
      openId: null,
      ...props,
      'onUpdate:openId': (id: string | null) => wrapper.setProps({ openId: id }),
      onInspect: (id: string) => wrapper.setProps({ selectedId: id }),
    },
  });
  return wrapper;
}

function tile(wrapper: VueWrapper, id: string) {
  return wrapper.get(`[data-block="${id}"] button`);
}

function hidden(wrapper: VueWrapper, id: string): boolean {
  return wrapper.get(`[data-block="${id}"]`).attributes('data-hidden') === 'true';
}

describe('Treemap', () => {
  it('draws every item as a tile inside the frame of its group', () => {
    const w = mountMap();
    expect(w.findAll('[data-frame]').map((f) => f.attributes('data-frame'))).toEqual(['xcode', 'rust', 'logs']);
    expect(w.findAll('[data-block]').map((b) => b.attributes('data-block'))).toEqual([
      'derived',
      'archives',
      'cache',
      'src',
      'reports',
    ]);
    expect(w.get('[data-frame="xcode"]').text()).toBe('Xcode ~597 MB');
    expect(tile(w, 'derived').text()).toContain('DerivedData');
    expect(tile(w, 'derived').text()).toContain('~440 MB');
    expect(w.get('[data-frame="xcode"]').attributes('style')).toContain('--kx-tile: var(--kx-map-blue)');
    expect(w.get('[data-block="reports"]').attributes('style')).toContain('--kx-tile: var(--kx-map-gray)');
  });

  it('fills what will be cleaned and stripes what is left out', () => {
    const w = mountMap();
    expect(tile(w, 'derived').attributes('data-fade')).toBe('included');
    expect(tile(w, 'archives').attributes('data-fade')).toBe('excluded');
    // An item that cannot be cleaned is left out too.
    expect(tile(w, 'reports').attributes('data-fade')).toBe('excluded');
    expect(tile(w, 'archives').attributes('aria-label')).toBe('Archives, ~157 MB, left out');
    expect(w.get('[data-part="legend"]').text()).toContain('Will be cleaned');
    expect(w.get('[data-part="legend"]').text()).toContain('Left out');
  });

  it('selects the tile or the group that is clicked', async () => {
    const w = mountMap();
    await tile(w, 'cache').trigger('click');
    expect(w.emitted('inspect')).toEqual([['cache']]);
    expect(tile(w, 'cache').attributes('aria-pressed')).toBe('true');
    await w.get('[data-frame="rust"] button').trigger('click');
    expect(w.emitted('inspect')?.at(-1)).toEqual(['rust']);
    expect(w.get('[data-frame="rust"]').attributes('data-selected')).toBe('true');
  });

  it('reports what the pointer is over, until it leaves the map', async () => {
    const w = mountMap();
    await tile(w, 'src').trigger('pointermove');
    await w.get('[data-frame="xcode"] button').trigger('pointermove');
    await w.get('[role="group"]').trigger('pointerleave');
    expect(w.emitted('hover')).toEqual([['src'], ['xcode'], [null]]);
  });

  it('zooms into the group of a double-clicked tile by moving the same tiles', async () => {
    const w = mountMap();
    const before = w.get('[data-block="derived"]');
    const element = before.element;
    const style = before.attributes('style');

    await tile(w, 'archives').trigger('click');
    await tile(w, 'archives').trigger('dblclick');
    await flushPromises();

    expect(w.emitted('update:openId')).toEqual([['xcode']]);
    expect(w.get('[data-block="derived"]').element).toBe(element);
    expect(w.get('[data-block="derived"]').attributes('style')).not.toBe(style);
    expect(hidden(w, 'derived')).toBe(false);
    // The rest stay in the map, faded away and out of the tab order.
    expect(hidden(w, 'cache')).toBe(true);
    expect(tile(w, 'cache').attributes('tabindex')).toBe('-1');
    // The tile that was double-clicked stays selected.
    expect(w.emitted('inspect')).toEqual([['archives']]);
    expect(w.get('[data-part="crumb"]').text()).toBe('Xcode · ~597 MB');
    expect(w.get('[data-part="crumb-root"]').text()).toBe('All found');
  });

  it('inspects the largest tile of a group opened from outside', async () => {
    const w = mountMap({ selectedId: 'derived' });
    await w.setProps({ openId: 'rust' });
    await flushPromises();
    expect(w.emitted('inspect')).toEqual([['cache']]);
  });

  it('zooms with Enter, and goes back with the breadcrumb or Escape', async () => {
    const w = mountMap();
    await tile(w, 'src').trigger('keydown', { key: 'Enter' });
    await flushPromises();
    expect(w.emitted('inspect')).toEqual([['src']]);
    expect(hidden(w, 'derived')).toBe(true);

    await w.get('[data-part="crumb-root"]').trigger('click');
    expect(hidden(w, 'derived')).toBe(false);
    expect(w.find('[data-part="crumb"]').exists()).toBe(false);
    expect(w.get('[data-part="crumb-root"]').text()).toBe('All found · ~788 MB');

    await w.get('[data-frame="xcode"]').trigger('dblclick');
    expect(hidden(w, 'src')).toBe(true);
    await tile(w, 'derived').trigger('keydown', { key: 'Escape' });
    expect(hidden(w, 'src')).toBe(false);
  });

  it('shows every group again when the open one is gone', async () => {
    const w = mountMap({ openId: 'xcode' });
    await w.setProps({ nodes: nodes.slice(1) });
    expect(hidden(w, 'cache')).toBe(false);
    expect(w.find('[data-part="crumb"]').exists()).toBe(false);
  });
});

describe('layoutMap', () => {
  const size = { width: 600, height: 400 };
  const within = (inner: { x: number; y: number; width: number; height: number }, outer: typeof inner) =>
    inner.x >= outer.x &&
    inner.y >= outer.y &&
    inner.x + inner.width <= outer.x + outer.width + 0.001 &&
    inner.y + inner.height <= outer.y + outer.height + 0.001;
  const canvas = { x: 0, y: 0, ...size };

  it('keeps every tile inside its frame and every frame inside the map', () => {
    for (const frame of layoutMap(nodes, null, size)) {
      expect(within(frame.rect, canvas)).toBe(true);
      for (const t of frame.tiles) expect(within(t.rect, frame.rect)).toBe(true);
    }
  });

  it('gives the open group the whole map and pushes the others off it', () => {
    const [xcode, ...others] = layoutMap(nodes, 'xcode', size);
    expect(xcode!.rect).toEqual(canvas);
    expect(xcode!.hidden).toBe(false);
    for (const frame of others) {
      expect(frame.hidden).toBe(true);
      const { x, y, width, height } = frame.rect;
      const overlaps = x < size.width - 8 && y < size.height - 8 && x + width > 8 && y + height > 8;
      expect(overlaps).toBe(false);
    }
  });
});
