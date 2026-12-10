import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../api/system', () => ({
  getFullDiskAccess: vi.fn(),
  openFullDiskAccessSettings: vi.fn(),
}));

import { getFullDiskAccess, openFullDiskAccessSettings } from '../../api/system';
import { currentLang } from '../../i18n';
import FullDiskAccessSheet from './FullDiskAccessSheet.vue';

const mounted: { unmount: () => void }[] = [];

function open() {
  const w = mount(FullDiskAccessSheet, { attachTo: document.body });
  mounted.push(w);
  return w;
}

beforeEach(() => {
  vi.useFakeTimers();
  currentLang.value = 'en';
  vi.mocked(getFullDiskAccess).mockReset().mockResolvedValue('denied');
  vi.mocked(openFullDiskAccessSettings).mockReset().mockResolvedValue(undefined);
});

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount();
  document.body.innerHTML = '';
  vi.useRealTimers();
});

const stage = (w: ReturnType<typeof open>) => w.get('[data-testid="fda-sheet"]').attributes('data-stage');

describe('FullDiskAccessSheet', () => {
  it('asks first: why, the steps, and the two buttons', () => {
    const w = open();
    expect(stage(w)).toBe('needed');
    expect(w.get('h2').text()).toBe('Allow Full Disk Access');
    expect(w.findAll('li')).toHaveLength(3);
    expect(w.get('[data-action="open"]').attributes('data-variant')).toBe('primary');
    expect(w.get('[data-action="not-now"]').text()).toBe('Not now');
    expect(w.get('[data-part="fda-art"]').attributes('data-state')).toBe('demo');
    expect(w.get('[data-part="fda-art"]').attributes('aria-hidden')).toBe('true');
    expect(getFullDiskAccess).not.toHaveBeenCalled();
  });

  it('puts the focus on Open System Settings, so Return does not dismiss it for good', async () => {
    const w = open();
    await flushPromises();
    expect(document.activeElement).toBe(w.get('[data-action="open"]').element);
  });

  it('"Not now" asks the caller to remember the dismissal', async () => {
    const w = open();
    await w.get('[data-action="not-now"]').trigger('click');
    expect(w.emitted('dismiss')).toHaveLength(1);
    expect(w.emitted('done')).toBeUndefined();
  });

  it('opens System Settings, then waits and keeps both buttons', async () => {
    const w = open();
    await w.get('[data-action="open"]').trigger('click');
    await flushPromises();
    expect(openFullDiskAccessSettings).toHaveBeenCalledTimes(1);
    expect(stage(w)).toBe('waiting');
    expect(w.get('[role="status"]').text()).toBe('Waiting for access…');
    expect(w.get('[data-part="fda-art"]').attributes('data-state')).toBe('waiting');
    expect(w.find('li').exists()).toBe(false);
    expect(w.get('[data-action="open"]').text()).toContain('Open System Settings again');
    expect(w.get('[data-action="open"]').attributes('data-variant')).toBe('secondary');
    await w.get('[data-action="not-now"]').trigger('click');
    expect(w.emitted('dismiss')).toHaveLength(1);
  });

  it('stays on the first step and says so when System Settings cannot be opened', async () => {
    vi.mocked(openFullDiskAccessSettings).mockRejectedValue(new Error('no'));
    const w = open();
    await w.get('[data-action="open"]').trigger('click');
    await flushPromises();
    expect(stage(w)).toBe('needed');
    expect(w.find('[data-testid="fda-open-failed"]').exists()).toBe(true);
  });

  it('re-checks on window focus and stays put while access is still denied', async () => {
    const w = open();
    await w.get('[data-action="open"]').trigger('click');
    await flushPromises();
    window.dispatchEvent(new Event('focus'));
    await flushPromises();
    expect(getFullDiskAccess).toHaveBeenCalledTimes(1);
    expect(stage(w)).toBe('waiting');
    expect(w.emitted('done')).toBeUndefined();
  });

  it('shows "granted" when access arrives, then closes itself after 1.2 s', async () => {
    const w = open();
    await w.get('[data-action="open"]').trigger('click');
    await flushPromises();
    vi.mocked(getFullDiskAccess).mockResolvedValue('granted');
    window.dispatchEvent(new Event('focus'));
    await flushPromises();
    expect(stage(w)).toBe('granted');
    expect(w.get('h2').text()).toBe('Full Disk Access is on');
    expect(w.findAll('button')).toHaveLength(0);
    // The drawn check takes the picture's place.
    expect(w.find('[data-part="fda-granted-mark"]').exists()).toBe(true);
    expect(w.find('[data-part="fda-art"]').exists()).toBe(false);
    expect(w.emitted('done')).toBeUndefined();
    vi.advanceTimersByTime(1199);
    expect(w.emitted('done')).toBeUndefined();
    vi.advanceTimersByTime(1);
    expect(w.emitted('done')).toHaveLength(1);
    // A stray Escape or click outside cannot dismiss it meanwhile.
    expect(w.emitted('dismiss')).toBeUndefined();
  });

  it('stops listening for focus once it is gone', async () => {
    const w = open();
    w.unmount();
    mounted.pop();
    window.dispatchEvent(new Event('focus'));
    await flushPromises();
    expect(getFullDiskAccess).not.toHaveBeenCalled();
  });
});
