import { describe, expect, it } from 'vitest';
import type { ConsumerItem } from '../../api/consumer';
import { currentLang } from '../../i18n';
import { formatSize, humanizeRule, itemTitle } from './format';

describe('results format', () => {
  it('shows scan sizes in decimal units, with the ~ of an estimate', () => {
    currentLang.value = 'en';
    expect(formatSize(0)).toBe('~0 B');
    expect(formatSize(512)).toBe('~512 B');
    expect(formatSize(12_300_000)).toBe('~12.3 MB');
    expect(formatSize(883_000_000)).toBe('~883 MB');
    // Would round to 1,000 MB: it moves up to the next unit instead.
    expect(formatSize(999_600_000)).toBe('~1 GB');
    expect(formatSize(1_040_000_000)).toBe('~1.04 GB');
    expect(formatSize(1_500_000_000_000)).toBe('~1.5 TB');

    currentLang.value = 'vi';
    expect(formatSize(1_040_000_000)).toBe('~1,04 GB');
    currentLang.value = 'en';
  });

  it('names an item by its title, else by its rule in words', () => {
    const untitled: ConsumerItem = { rule: 'xcode.derived-data' } as ConsumerItem;
    expect(itemTitle({ ...untitled, title: 'Xcode build files' })).toBe('Xcode build files');
    // An empty title counts as none.
    expect(itemTitle({ ...untitled, title: '' })).toBe('Derived data');

    expect(humanizeRule('xcode.derived-data')).toBe('Derived data');
    expect(humanizeRule('node.npm_cache')).toBe('Npm cache');
    expect(humanizeRule('go')).toBe('Go');
  });
});
