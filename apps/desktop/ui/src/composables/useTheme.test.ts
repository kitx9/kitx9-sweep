import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { disposeTheme, initTheme, THEME_STORAGE_KEY, useTheme } from './useTheme';

type Listener = (event: { matches: boolean }) => void;

function fakeMedia(initial: boolean) {
  const listeners = new Set<Listener>();
  const media = {
    matches: initial,
    addEventListener: (_: string, l: Listener) => listeners.add(l),
    removeEventListener: (_: string, l: Listener) => listeners.delete(l),
    emit(matches: boolean) {
      media.matches = matches;
      for (const l of listeners) l({ matches });
    },
    listeners,
  };
  window.matchMedia = vi.fn(() => media as unknown as MediaQueryList);
  return media;
}

const root = () => document.documentElement;

beforeEach(() => {
  window.localStorage.clear();
  delete root().dataset.theme;
});

afterEach(() => {
  disposeTheme();
  vi.restoreAllMocks();
});

describe('useTheme', () => {
  it('follows the system setting by default', () => {
    const media = fakeMedia(true);
    initTheme();
    const { preference, resolved } = useTheme();
    expect(preference.value).toBe('system');
    expect(resolved.value).toBe('dark');
    expect(root().dataset.theme).toBe('dark');

    media.emit(false);
    expect(resolved.value).toBe('light');
    expect(root().dataset.theme).toBe('light');
  });

  it('remembers an explicit choice and ignores the system for it', () => {
    const media = fakeMedia(false);
    initTheme();
    const { setTheme, resolved } = useTheme();
    setTheme('dark');
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBe('dark');
    expect(root().dataset.theme).toBe('dark');
    expect(root().style.colorScheme).toBe('dark');

    media.emit(false);
    expect(resolved.value).toBe('dark');
  });

  it('restores the remembered choice on start', () => {
    fakeMedia(true);
    window.localStorage.setItem(THEME_STORAGE_KEY, 'light');
    initTheme();
    expect(useTheme().preference.value).toBe('light');
    expect(root().dataset.theme).toBe('light');
  });

  it('treats an unknown stored value as System', () => {
    fakeMedia(false);
    window.localStorage.setItem(THEME_STORAGE_KEY, 'sepia');
    initTheme();
    expect(useTheme().preference.value).toBe('system');
  });

  it('keeps working when storage throws', () => {
    fakeMedia(false);
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('denied');
    });
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('denied');
    });
    expect(() => initTheme()).not.toThrow();
    const { setTheme, resolved } = useTheme();
    expect(() => setTheme('dark')).not.toThrow();
    expect(resolved.value).toBe('dark');
    expect(root().dataset.theme).toBe('dark');
  });

  it('stops listening to the system after dispose', () => {
    const media = fakeMedia(false);
    initTheme();
    expect(media.listeners.size).toBe(1);
    disposeTheme();
    expect(media.listeners.size).toBe(0);
  });
});
