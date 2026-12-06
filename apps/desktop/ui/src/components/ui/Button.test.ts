import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import Button from './Button.vue';

describe('Button', () => {
  it('is a secondary, non-submitting button by default', () => {
    const w = mount(Button, { slots: { default: 'Rescan' } });
    const b = w.get('button');
    expect(b.text()).toBe('Rescan');
    expect(b.attributes('type')).toBe('button');
    expect(b.attributes('data-variant')).toBe('secondary');
  });

  it.each([
    ['primary', 'bg-accent'],
    ['secondary', 'bg-surface'],
    ['danger', 'bg-danger-solid'],
    ['ghost', 'bg-transparent'],
  ] as const)('styles the %s variant from tokens', (variant, cls) => {
    const w = mount(Button, { props: { variant } });
    expect(w.get('button').classes()).toContain(cls);
  });

  it('emits click when enabled', async () => {
    const w = mount(Button);
    await w.get('button').trigger('click');
    expect(w.emitted('click')).toHaveLength(1);
  });

  it('does not emit click when disabled', async () => {
    const w = mount(Button, { props: { disabled: true } });
    expect(w.get('button').attributes('disabled')).toBeDefined();
    await w.get('button').trigger('click');
    expect(w.emitted('click')).toBeUndefined();
  });

  it('shows a spinner and blocks clicks while loading', async () => {
    const w = mount(Button, { props: { loading: true }, slots: { default: 'Apply' } });
    const b = w.get('button');
    expect(b.attributes('aria-busy')).toBe('true');
    expect(b.attributes('disabled')).toBeDefined();
    expect(b.find('svg').exists()).toBe(true);
    await b.trigger('click');
    expect(w.emitted('click')).toBeUndefined();
  });
});
