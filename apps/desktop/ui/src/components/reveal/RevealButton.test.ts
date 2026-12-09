import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { applyWindowLook, type WindowOs } from '../../composables/useWindowLook';
import { currentLang } from '../../i18n';
import RevealButton from './RevealButton.vue';
import { revealAriaKey, revealLabelKey } from './revealLabel';

function setOs(os: WindowOs): void {
  applyWindowLook({ os, translucent: false });
}

beforeEach(() => {
  currentLang.value = 'en';
  setOs('macos');
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockResolvedValue(true);
});

describe('revealLabelKey', () => {
  it('picks the wording by OS', () => {
    expect(revealLabelKey('macos')).toBe('details.reveal.macos');
    expect(revealLabelKey('windows')).toBe('details.reveal.windows');
    expect(revealLabelKey('linux')).toBe('details.reveal.linux');
    expect(revealAriaKey('windows')).toBe('history.reveal.windows');
  });
});

describe('RevealButton', () => {
  it.each([
    ['macos', 'Show in Finder'],
    ['windows', 'Show in Explorer'],
    ['linux', 'Show in folder'],
  ] as const)('on %s it says "%s"', async (os, text) => {
    setOs(os);
    const w = mount(RevealButton, { props: { path: '/a/b' } });
    await flushPromises();
    expect(w.get('button').text()).toBe(text);
  });

  it('has Vietnamese wording per OS', async () => {
    currentLang.value = 'vi';
    const seen = new Set<string>();
    for (const os of ['macos', 'windows', 'linux'] as const) {
      setOs(os);
      const w = mount(RevealButton, { props: { path: '/a/b' } });
      await flushPromises();
      const text = w.get('button').text();
      expect(text).not.toContain('details.reveal');
      seen.add(text);
    }
    expect(seen.size).toBe(3);
  });

  it('names the item on the icon button, per OS', async () => {
    setOs('windows');
    const w = mount(RevealButton, { props: { path: '/a/b', variant: 'icon', title: 'target' } });
    await flushPromises();
    expect(w.get('button').attributes('aria-label')).toBe('Show target in Explorer');
    expect(w.get('button').text()).toBe('');
  });

  it('asks the backend whether the path exists, and reveals it on click', async () => {
    const w = mount(RevealButton, { props: { path: '/a/b', runId: 'run-1' } });
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('path_exists', { path: '/a/b', runId: 'run-1' });
    expect(w.get('button').attributes('disabled')).toBeUndefined();

    await w.get('button').trigger('click');
    expect(invoke).toHaveBeenCalledWith('reveal_path', { path: '/a/b', runId: 'run-1' });
  });

  it('is off, with a tooltip, when the path is no longer there', async () => {
    vi.mocked(invoke).mockResolvedValue(false);
    const w = mount(RevealButton, { props: { path: '/a/b' } });
    await flushPromises();
    expect(w.get('button').attributes('disabled')).toBeDefined();
    expect(w.get('[data-part="reveal"]').attributes('title')).toBe(
      'This folder is no longer there.',
    );
    await w.get('button').trigger('click');
    expect(invoke).not.toHaveBeenCalledWith('reveal_path', expect.anything());
  });

  it('is off without a path and checks again when the path changes', async () => {
    const w = mount(RevealButton, { props: { path: null } });
    await flushPromises();
    expect(w.get('button').attributes('disabled')).toBeDefined();
    expect(invoke).not.toHaveBeenCalled();

    await w.setProps({ path: '/c/d' });
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('path_exists', { path: '/c/d', runId: null });
    expect(w.get('button').attributes('disabled')).toBeUndefined();
  });

  it('goes off when the reveal fails because the path vanished', async () => {
    let checks = 0;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'reveal_path') throw new Error('gone');
      return cmd === 'path_exists' ? checks++ === 0 : undefined;
    });
    const w = mount(RevealButton, { props: { path: '/a/b' } });
    await flushPromises();
    expect(w.get('button').attributes('disabled')).toBeUndefined();
    await w.get('button').trigger('click');
    await flushPromises();
    expect(w.get('button').attributes('disabled')).toBeDefined();
  });
});
