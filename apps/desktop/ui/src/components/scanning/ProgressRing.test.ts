import { mount } from '@vue/test-utils';
import { afterEach, describe, expect, it, vi } from 'vitest';
import ProgressRing from './ProgressRing.vue';

/** The track's length: the arc is this long at 100 %. */
const CIRCUMFERENCE = 2 * Math.PI * 104;

function stubMotion(matches: boolean): (event: { matches: boolean }) => void {
  const media = {
    matches,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  };
  vi.stubGlobal('matchMedia', vi.fn(() => media));
  return (event) => {
    const listener = media.addEventListener.mock.calls[0]?.[1] as
      | ((e: { matches: boolean }) => void)
      | undefined;
    listener?.(event);
  };
}

function arcOf(wrapper: ReturnType<typeof mount>) {
  return wrapper.get('[data-part="ring-arc"]').element as SVGElement;
}

afterEach(() => vi.unstubAllGlobals());

describe('ProgressRing', () => {
  it('draws its arc in proportion to the value and reads the value out', () => {
    const wrapper = mount(ProgressRing, {
      props: { value: 77, label: 'Scan', valueText: '77 percent done, ~786 MB found so far' },
    });
    const ring = wrapper.get('[role="progressbar"]');

    expect(Number.parseFloat(arcOf(wrapper).style.strokeDashoffset)).toBeCloseTo(
      CIRCUMFERENCE * 0.23,
      5,
    );
    expect(ring.attributes()).toMatchObject({
      'aria-label': 'Scan',
      'aria-valuemin': '0',
      'aria-valuemax': '100',
      'aria-valuenow': '77',
      'aria-valuetext': '77 percent done, ~786 MB found so far',
    });
  });

  it('follows new values and stays between 0 and 100', async () => {
    const wrapper = mount(ProgressRing, { props: { value: 0, label: 'Scan' } });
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

  it('eases to new values, and jumps under prefers-reduced-motion', async () => {
    const motion = stubMotion(false);
    const wrapper = mount(ProgressRing, { props: { value: 40, label: 'Scan' } });
    const arc = arcOf(wrapper);

    expect(arc.style.transitionProperty).toBe('stroke-dashoffset');
    expect(arc.style.transitionDuration).toBe('1600ms');

    motion({ matches: true });
    await vi.waitFor(() => expect(arc.style.transitionDuration).toBe('0ms'));

    wrapper.unmount();
    stubMotion(true);
    expect(arcOf(mount(ProgressRing, { props: { value: 40, label: 'Scan' } })).style.transitionDuration).toBe('0ms');
  });
});
