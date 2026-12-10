import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import ScanRing from './ScanRing.vue';

/** The track's length: the arc is this long at 100 %. */
const CIRCUMFERENCE = 2 * Math.PI * 62;

function arcOf(wrapper: ReturnType<typeof mount>) {
  return wrapper.get('[data-part="ring-arc"]').element as SVGElement;
}

describe('ScanRing', () => {
  it('draws its arc in proportion to the value and reads the value out', () => {
    const wrapper = mount(ScanRing, {
      props: { value: 77, label: 'Scan', valueText: '77 percent done, ~786 MB found so far' },
    });

    expect(Number.parseFloat(arcOf(wrapper).style.strokeDashoffset)).toBeCloseTo(CIRCUMFERENCE * 0.23, 5);
    expect(wrapper.get('[role="progressbar"]').attributes()).toMatchObject({
      'aria-label': 'Scan',
      'aria-valuemin': '0',
      'aria-valuemax': '100',
      'aria-valuenow': '77',
      'aria-valuetext': '77 percent done, ~786 MB found so far',
    });
  });

  it('follows new values and stays between 0 and 100', async () => {
    const wrapper = mount(ScanRing, { props: { value: 0, label: 'Scan' } });
    const ring = wrapper.get('[role="progressbar"]');

    // Round caps would still show a dot at 0 %.
    expect(arcOf(wrapper).style.opacity).toBe('0');

    await wrapper.setProps({ value: 150 });
    expect(Number.parseFloat(arcOf(wrapper).style.strokeDashoffset)).toBe(0);
    expect(arcOf(wrapper).style.opacity).toBe('1');
    expect(ring.attributes('aria-valuenow')).toBe('100');

    await wrapper.setProps({ value: -4 });
    expect(Number.parseFloat(arcOf(wrapper).style.strokeDashoffset)).toBeCloseTo(CIRCUMFERENCE, 5);
    expect(ring.attributes('aria-valuenow')).toBe('0');
  });

  it('turns grey once stopped', async () => {
    const wrapper = mount(ScanRing, { props: { value: 40, label: 'Scan' } });
    expect(arcOf(wrapper).getAttribute('stroke')).toBe('var(--kx-accent)');

    await wrapper.setProps({ stopped: true });
    expect(arcOf(wrapper).getAttribute('stroke')).toBe('var(--kx-subtle)');
  });
});
