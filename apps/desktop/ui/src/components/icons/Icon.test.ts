import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import { CATEGORY_ICON, categoryIcon } from './categories';
import Icon from './Icon.vue';
import { ICON_NAMES, ICONS, iconShapes } from './icons';
import { ICON_SIZES, ICON_STROKE } from './sizes';

describe('Icon', () => {
  it('draws the named icon at 16 px, hidden from screen readers', () => {
    const w = mount(Icon, { props: { name: 'trash' } });
    const svg = w.get('svg');
    expect(svg.attributes()).toMatchObject({
      'data-icon': 'trash',
      width: '16',
      height: '16',
      viewBox: '0 0 24 24',
      stroke: 'currentColor',
      fill: 'none',
      'stroke-linecap': 'round',
      'stroke-linejoin': 'round',
      'aria-hidden': 'true',
    });
    expect(svg.attributes('role')).toBeUndefined();
    expect(w.findAll('path')).toHaveLength(ICONS.trash.length);
  });

  it('follows the size with its stroke', () => {
    for (const size of ICON_SIZES) {
      const svg = mount(Icon, { props: { name: 'check', size } }).get('svg');
      expect(svg.attributes('width')).toBe(String(size));
      expect(svg.attributes('stroke-width')).toBe(String(ICON_STROKE[size]));
    }
    expect(ICON_STROKE[24]).toBe(1.5);
  });

  it('is named for screen readers when it has a title', () => {
    const w = mount(Icon, { props: { name: 'lock', title: 'Locked' } });
    const svg = w.get('svg');
    expect(svg.attributes('role')).toBe('img');
    expect(svg.attributes('aria-label')).toBe('Locked');
    expect(svg.attributes('aria-hidden')).toBeUndefined();
    expect(w.get('title').text()).toBe('Locked');
  });

  it('turns only when asked to', () => {
    expect(mount(Icon, { props: { name: 'spinner', spin: true } }).classes()).toContain('kx-icon-spin');
    expect(mount(Icon, { props: { name: 'spinner' } }).classes()).not.toContain('kx-icon-spin');
  });

  it('fills and fades the parts that ask for it', () => {
    const half = mount(Icon, { props: { name: 'appearance' } }).findAll('path');
    expect(half[1].attributes('fill')).toBe('currentColor');
    const track = mount(Icon, { props: { name: 'spinner' } }).findAll('path');
    expect(track[0].attributes('opacity')).toBe('0.25');
  });
});

describe('the icon set', () => {
  it('names every icon in kebab case and draws it with plain path data', () => {
    expect(ICON_NAMES.length).toBeGreaterThan(60);
    for (const name of ICON_NAMES) {
      expect(name).toMatch(/^[a-z]+(-[a-z]+)*$/);
      const shapes = iconShapes(name);
      expect(shapes.length).toBeGreaterThan(0);
      for (const { d } of shapes) {
        expect(d).toMatch(/^M[-\d. ,MLHVCSQTAZmlhvcsqtaz]+$/);
        expect(d).not.toMatch(/NaN|Infinity/);
      }
    }
  });

  it('has an icon for every rule group and a folder for an unknown one', () => {
    for (const icon of Object.values(CATEGORY_ICON)) expect(ICON_NAMES).toContain(icon);
    expect(categoryIcon('project_build')).toBe('folder-code');
    expect(categoryIcon('something-new')).toBe('folder');
  });
});
