import { afterEach, describe, expect, it } from 'vitest';
import { currentLang } from './i18n';
import { formatPath, formatTime, homeDir } from './format';

afterEach(() => {
  currentLang.value = 'en';
  homeDir.value = null;
});

describe('formatPath', () => {
  it('shortens only with the backend-provided home dir', () => {
    expect(formatPath('/home/u/.cache/x', '/home/u')).toBe('~/.cache/x');
    expect(formatPath('C:\\Users\\u\\AppData', 'C:\\Users\\u\\')).toBe('~\\AppData');
    expect(formatPath('/home/u2/x', '/home/u')).toBe('/home/u2/x');
  });

  it('never guesses the home dir from OS patterns', () => {
    expect(formatPath('/Users/someone/x', null)).toBe('/Users/someone/x');
    expect(formatPath('/home/someone/x')).toBe('/home/someone/x');
  });

  it('uses the shared home dir by default', () => {
    homeDir.value = '/home/u';
    expect(formatPath('/home/u/a')).toBe('~/a');
  });
});

describe('formatTime', () => {
  it('formats with the app language, not the OS locale', () => {
    const ts = Date.UTC(2026, 0, 5, 12, 0);
    const en = formatTime(ts, 'en');
    const vi = formatTime(ts, 'vi');
    expect(en).toBe(
      new Intl.DateTimeFormat('en-US', { dateStyle: 'medium', timeStyle: 'short' }).format(ts),
    );
    expect(vi).toBe(
      new Intl.DateTimeFormat('vi-VN', { dateStyle: 'medium', timeStyle: 'short' }).format(ts),
    );
    currentLang.value = 'vi';
    expect(formatTime(ts)).toBe(vi);
  });
});
