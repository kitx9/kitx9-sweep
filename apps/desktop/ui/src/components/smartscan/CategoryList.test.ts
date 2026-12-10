import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it } from 'vitest';
import { currentLang } from '../../i18n';
import CategoryList from './CategoryList.vue';
import type { CategoryRow } from './categories';

describe('CategoryList', () => {
  beforeEach(() => {
    currentLang.value = 'en';
  });

  it('ticks rows off in place while a scan runs', () => {
    const rows: CategoryRow[] = [
      { key: 'caches', state: 'done', bytes: 7_840_000_000, estimate: true },
      { key: 'builds', state: 'done', bytes: 0 },
      { key: 'projects', state: 'scanning', bytes: null },
      { key: 'logs', state: 'waiting', bytes: null },
    ];

    const wrapper = mount(CategoryList, { props: { title: 'Looking in', rows } });

    const items = wrapper.findAll('li');
    expect(wrapper.get('h2').text()).toBe('Looking in');
    expect(items.map((li) => li.get('[data-part="category-status"]').text())).toEqual([
      'Done ~7.84 GB',
      'Done Nothing here',
      'Scanning…',
      'Waiting',
    ]);
    expect(items[0]!.find('[data-icon="check"]').exists()).toBe(true);
    expect(items[2]!.find('[data-icon="spinner"]').exists()).toBe(true);
    expect(items[3]!.find('[data-icon="spinner"]').exists()).toBe(false);
  });
});
