import { mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { currentLang } from '../../i18n';
import ScanOrb from './ScanOrb.vue';

describe('ScanOrb', () => {
  beforeEach(() => {
    currentLang.value = 'en';
    vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame'] });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('is the Scan button while idle', async () => {
    const wrapper = mount(ScanOrb);

    await wrapper.get('[data-action="scan"]').trigger('click');

    expect(wrapper.emitted('scan')).toHaveLength(1);
    expect(wrapper.classes()).not.toContain('is-ring');
    expect(wrapper.find('[role="progressbar"]').exists()).toBe(false);
  });

  it('turns the same element into the ring when the state changes', async () => {
    const wrapper = mount(ScanOrb);
    const element = wrapper.element;

    await wrapper.setProps({ state: 'scanning', progress: 42, found: '~12.4 GB' });

    expect(wrapper.element).toBe(element);
    expect(wrapper.classes()).toContain('is-ring');
    expect(wrapper.get('[data-action="scan"]').attributes('disabled')).toBeDefined();
    const bar = wrapper.get('[role="progressbar"]');
    expect(bar.attributes('aria-valuenow')).toBe('42');
    expect(bar.text()).toContain('~12.4 GB');
    expect(bar.text()).toContain('42% · found');
    const arc = wrapper.get('[data-part="ring-arc"]');
    const length = Number(arc.attributes('stroke-dasharray'));
    expect(Number(arc.attributes('stroke-dashoffset'))).toBeCloseTo(length * 0.58);
  });

  it('mounts as the button and morphs when it appears already scanning', async () => {
    const wrapper = mount(ScanOrb, { props: { state: 'scanning' } });
    expect(wrapper.classes()).not.toContain('is-ring');

    vi.advanceTimersToNextFrame();
    vi.advanceTimersToNextFrame();
    await wrapper.vm.$nextTick();

    expect(wrapper.classes()).toContain('is-ring');
  });

  it('shows the ring at once without morphIn, and keeps progress within 0 to 100', () => {
    const wrapper = mount(ScanOrb, { props: { state: 'done', progress: 130, morphIn: false } });

    expect(wrapper.classes()).toContain('is-ring');
    expect(wrapper.get('[role="progressbar"]').attributes('aria-valuenow')).toBe('100');
    expect(Number(wrapper.get('[data-part="ring-arc"]').attributes('stroke-dashoffset'))).toBe(0);
  });
});
