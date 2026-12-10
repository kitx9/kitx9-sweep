import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../api/system', () => ({ getFullDiskAccess: vi.fn() }));

import { getFullDiskAccess } from '../api/system';
import { FDA_DISMISSED_KEY, useFullDiskAccessPrompt } from './useFullDiskAccessPrompt';
import { applyWindowLook } from './useWindowLook';

beforeEach(() => {
  window.localStorage.clear();
  vi.mocked(getFullDiskAccess).mockReset().mockResolvedValue('denied');
  applyWindowLook({ os: 'macos', translucent: false });
  useFullDiskAccessPrompt().finish();
});

describe('useFullDiskAccessPrompt', () => {
  it('shows on macOS when access is denied', async () => {
    const prompt = useFullDiskAccessPrompt();
    await prompt.start();
    expect(prompt.visible.value).toBe(true);
  });

  it.each(['granted', 'unknown', 'not_applicable'] as const)('stays hidden when the probe says %s', async (state) => {
    vi.mocked(getFullDiskAccess).mockResolvedValue(state);
    const prompt = useFullDiskAccessPrompt();
    await prompt.start();
    expect(prompt.visible.value).toBe(false);
  });

  it.each(['windows', 'linux'] as const)('never asks on %s, not even to probe', async (os) => {
    applyWindowLook({ os, translucent: false });
    const prompt = useFullDiskAccessPrompt();
    await prompt.start();
    expect(prompt.visible.value).toBe(false);
    expect(getFullDiskAccess).not.toHaveBeenCalled();
  });

  it('remembers "Not now" and does not ask again', async () => {
    const prompt = useFullDiskAccessPrompt();
    await prompt.start();
    prompt.dismiss();
    expect(prompt.visible.value).toBe(false);
    expect(window.localStorage.getItem(FDA_DISMISSED_KEY)).toBe('1');
    vi.mocked(getFullDiskAccess).mockClear();
    await prompt.start();
    expect(getFullDiskAccess).not.toHaveBeenCalled();
    expect(prompt.visible.value).toBe(false);
  });

  it('closing after a grant does not write the dismissal flag', async () => {
    const prompt = useFullDiskAccessPrompt();
    await prompt.start();
    prompt.finish();
    expect(prompt.visible.value).toBe(false);
    expect(window.localStorage.getItem(FDA_DISMISSED_KEY)).toBeNull();
  });

  it('stays quiet when the probe fails', async () => {
    vi.mocked(getFullDiskAccess).mockRejectedValue(new Error('boom'));
    const prompt = useFullDiskAccessPrompt();
    await prompt.start();
    expect(prompt.visible.value).toBe(false);
  });

  it('opens again from the sidebar chip, even after "Not now"', () => {
    const prompt = useFullDiskAccessPrompt();
    prompt.dismiss();
    prompt.open();
    expect(prompt.visible.value).toBe(true);
  });
});
