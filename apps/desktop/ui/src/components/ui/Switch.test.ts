import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import Switch from './Switch.vue';

describe('Switch', () => {
  it('is a switch that reports its state', () => {
    const on = mount(Switch, { props: { modelValue: true, label: 'Notify me' } });
    const b = on.get('button');
    expect(b.attributes('role')).toBe('switch');
    expect(b.attributes('type')).toBe('button');
    expect(b.attributes('aria-checked')).toBe('true');
    expect(b.attributes('aria-label')).toBe('Notify me');
    expect(b.classes()).toContain('bg-accent');

    const off = mount(Switch, { props: { modelValue: false } });
    expect(off.get('button').attributes('aria-checked')).toBe('false');
    expect(off.get('button').classes()).toContain('bg-surface-3');
  });

  it('emits the opposite value when clicked', async () => {
    const w = mount(Switch, { props: { modelValue: false } });
    await w.get('button').trigger('click');
    expect(w.emitted('update:modelValue')).toEqual([[true]]);
    await w.setProps({ modelValue: true });
    await w.get('button').trigger('click');
    expect(w.emitted('update:modelValue')).toEqual([[true], [false]]);
  });

  it('does nothing when disabled', async () => {
    const w = mount(Switch, { props: { modelValue: false, disabled: true } });
    expect(w.get('button').attributes('disabled')).toBeDefined();
    await w.get('button').trigger('click');
    expect(w.emitted('update:modelValue')).toBeUndefined();
  });
});
