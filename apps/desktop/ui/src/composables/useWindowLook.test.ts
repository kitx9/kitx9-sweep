import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

import { applyWindowLook, guessOs, initWindowLook, useWindowLook } from './useWindowLook';

beforeEach(() => {
  invoke.mockReset();
  delete document.documentElement.dataset.os;
  delete document.documentElement.dataset.translucent;
});

describe('useWindowLook', () => {
  it('guesses the OS from the user agent', () => {
    expect(guessOs('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15')).toBe('macos');
    expect(guessOs('Mozilla/5.0 (Windows NT 10.0; Win64; x64) Edg/120.0')).toBe('windows');
    expect(guessOs('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15')).toBe('linux');
  });

  it('writes the look the backend reports to <html>', async () => {
    invoke.mockResolvedValue({ os: 'macos', translucent: true });
    await initWindowLook();
    expect(invoke).toHaveBeenCalledWith('window_look');
    expect(document.documentElement.dataset.os).toBe('macos');
    expect(document.documentElement.dataset.translucent).toBe('');
    expect(useWindowLook().look.value).toEqual({ os: 'macos', translucent: true });
  });

  it('keeps an opaque window when the OS has no material', () => {
    applyWindowLook({ os: 'windows', translucent: false });
    expect(document.documentElement.dataset.os).toBe('windows');
    expect('translucent' in document.documentElement.dataset).toBe(false);
  });

  it('keeps the guess, opaque, outside the Tauri runtime', async () => {
    invoke.mockRejectedValue(new Error('no runtime'));
    await initWindowLook();
    expect(document.documentElement.dataset.os).toBe(guessOs(navigator.userAgent));
    expect('translucent' in document.documentElement.dataset).toBe(false);
  });
});
