import { describe, expect, it } from 'vitest';
import type { ConsumerItem } from '../../api/consumer';
import { humanizeRule, itemTitle } from './format';

describe('results item wording', () => {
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
