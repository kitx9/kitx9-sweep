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
  it('shows local time with the UTC offset, whatever the language', () => {
    const ts = Date.UTC(2026, 0, 5, 12, 0);
    const d = new Date(ts);
    const off = -d.getTimezoneOffset();
    const sign = off < 0 ? '-' : '+';
    const hh = String(Math.trunc(Math.abs(off) / 60)).padStart(2, '0');
    const mm = String(Math.abs(off) % 60).padStart(2, '0');
    const pad = (n: number) => String(n).padStart(2, '0');
    const expected = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())} ${sign}${hh}:${mm}`;
    expect(formatTime(ts)).toBe(expected);
    currentLang.value = 'vi';
    expect(formatTime(ts)).toBe(expected);
    expect(formatTime(ts)).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}:\d{2} [+-]\d{2}:\d{2}$/);
  });
});
