import { afterEach, describe, expect, it } from 'vitest';
import { currentLang } from './i18n';
import { formatDecimalBytes, formatPath, formatSize, formatTime, homeDir } from './format';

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

describe('formatDecimalBytes', () => {
  it('uses decimal units with three significant digits', () => {
    expect(formatDecimalBytes(842)).toBe('842 B');
    expect(formatDecimalBytes(8_150)).toBe('8.15 KB');
    expect(formatDecimalBytes(81_500)).toBe('81.5 KB');
    expect(formatDecimalBytes(815_000)).toBe('815 KB');
    // 842 MiB, as the design README rounds it.
    expect(formatDecimalBytes(842 * 1024 * 1024)).toBe('883 MB');
    expect(formatDecimalBytes(1_043_000_000)).toBe('1.04 GB');
    expect(formatDecimalBytes(12_340_000_000)).toBe('12.3 GB');
    expect(formatDecimalBytes(123_000_000_000)).toBe('123 GB');
    expect(formatDecimalBytes(1_230_000_000_000)).toBe('1.23 TB');
  });

  it('carries a value that rounds up to 1000 into the next unit', () => {
    expect(formatDecimalBytes(999_600)).toBe('1.00 MB');
    expect(formatDecimalBytes(999_949_999)).toBe('1.00 GB');
  });

  it('shows zero and unknown sizes as 0 B', () => {
    expect(formatDecimalBytes(0)).toBe('0 B');
    expect(formatDecimalBytes(-5)).toBe('0 B');
    expect(formatDecimalBytes(Number.NaN)).toBe('0 B');
    expect(formatDecimalBytes(Number.POSITIVE_INFINITY)).toBe('0 B');
  });
});

describe('formatSize', () => {
  it('shows decimal units like Finder', () => {
    expect(formatSize(0)).toBe('0 B');
    expect(formatSize(999)).toBe('999 B');
    expect(formatSize(1000)).toBe('1 KB');
    expect(formatSize(12_345)).toBe('12 KB');
    expect(formatSize(1_500_000)).toBe('1.5 MB');
    expect(formatSize(12_345_678)).toBe('12.3 MB');
    expect(formatSize(842 * 1024 ** 2)).toBe('882.9 MB');
    expect(formatSize(883_000_000)).toBe('883 MB');
    expect(formatSize(1_040_000_000)).toBe('1.04 GB');
    expect(formatSize(123_456_789_012)).toBe('123.46 GB');
    expect(formatSize(1_500_000_000_000)).toBe('1.5 TB');
  });

  it('rounds on the byte count, half up', () => {
    expect(formatSize(1_449_999)).toBe('1.4 MB');
    expect(formatSize(1_450_000)).toBe('1.5 MB');
  });

  it('moves up a unit when rounding reaches 1000', () => {
    expect(formatSize(999_499)).toBe('999 KB');
    expect(formatSize(999_500)).toBe('1 MB');
    expect(formatSize(999_999_999)).toBe('1 GB');
    expect(formatSize(999_994_999_999)).toBe('999.99 GB');
    expect(formatSize(999_995_000_000)).toBe('1 TB');
  });
});
