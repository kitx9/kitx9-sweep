import { afterEach, describe, expect, it } from 'vitest';
import { currentLang } from './i18n';
import { formatEstimate, formatPath, formatSize, formatTime, homeDir } from './format';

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

describe('formatSize', () => {
  it('uses decimal units with three significant digits, like Finder', () => {
    expect(formatSize(842)).toBe('842 B');
    expect(formatSize(1000)).toBe('1 KB');
    expect(formatSize(1_500)).toBe('1.5 KB');
    expect(formatSize(8_150)).toBe('8.15 KB');
    expect(formatSize(81_500)).toBe('81.5 KB');
    expect(formatSize(815_000)).toBe('815 KB');
    // 842 MiB, as the design README rounds it.
    expect(formatSize(842 * 1024 * 1024)).toBe('883 MB');
    expect(formatSize(1_043_000_000)).toBe('1.04 GB');
    expect(formatSize(12_340_000_000)).toBe('12.3 GB');
    expect(formatSize(65_500_000_000)).toBe('65.5 GB');
    expect(formatSize(123_000_000_000)).toBe('123 GB');
    expect(formatSize(1_230_000_000_000)).toBe('1.23 TB');
  });

  it('drops trailing zeros', () => {
    expect(formatSize(20_000_000_000)).toBe('20 GB');
    expect(formatSize(1_500_000)).toBe('1.5 MB');
    expect(formatSize(2_000)).toBe('2 KB');
  });

  it('carries a value that rounds up to 1000 into the next unit', () => {
    expect(formatSize(999_499)).toBe('999 KB');
    expect(formatSize(999_600)).toBe('1 MB');
    expect(formatSize(999_949_999)).toBe('1 GB');
  });

  it('shows zero and unknown sizes as 0 B', () => {
    expect(formatSize(0)).toBe('0 B');
    expect(formatSize(-5)).toBe('0 B');
    expect(formatSize(Number.NaN)).toBe('0 B');
    expect(formatSize(Number.POSITIVE_INFINITY)).toBe('0 B');
  });
});

describe('formatEstimate', () => {
  it('keeps the ~ of a scan estimate', () => {
    expect(formatEstimate(842 * 1024 * 1024)).toBe('~883 MB');
    expect(formatEstimate(0)).toBe('~0 B');
  });
});
