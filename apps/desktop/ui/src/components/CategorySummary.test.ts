import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import type { ItemView } from '../api/types.gen';
import CategorySummary from './CategorySummary.vue';

function item(id: string, category: ItemView['category']): ItemView {
  return {
    id,
    path: `/p/${id}`,
    category,
    risk: 'regenerable',
    bytes_logical: 10,
    bytes_reclaimable: 10,
    estimate: false,
    reason: 'r',
    cost: null,
    rule: 'x',
    held_by: [],
    contains_protected: false,
    selected: true,
    plannable: true,
  } as unknown as ItemView;
}

describe('CategorySummary', () => {
  it('labels the counts as items', () => {
    const wrapper = mount(CategorySummary, {
      props: { items: [item('a', 'rust'), item('b', 'rust'), item('c', 'node')], selectedCategory: 'all' },
    });
    const text = wrapper.text();
    expect(text).toContain('3 items');
    expect(text).toContain('2 items');
    expect(text).toContain('1 item');
  });
});
