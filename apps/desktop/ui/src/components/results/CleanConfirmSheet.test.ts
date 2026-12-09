import { mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { ConsumerItem } from '../../api/consumer';
import { currentLang } from '../../i18n';
import CleanConfirmSheet from './CleanConfirmSheet.vue';

const MB = 1_000_000;

function item(id: string, risk: ConsumerItem['risk']): ConsumerItem {
  return {
    schema: 'kitx9-sweep/item@3',
    id,
    path: `/Users/u/Library/${id}`,
    category: 'xcode',
    risk,
    bytes_logical: 100 * MB,
    bytes_reclaimable: 100 * MB,
    estimate: true,
    reason: 'Reason',
    cost: null,
    rule: `xcode.${id}`,
    held_by: [],
    selected: true,
    plannable: true,
    title: id,
  };
}

const mounted: VueWrapper[] = [];

function open(items: ConsumerItem[]) {
  const wrapper = mount(CleanConfirmSheet, { props: { items } });
  mounted.push(wrapper);
  return wrapper;
}

beforeEach(() => {
  currentLang.value = 'en';
});

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount();
  document.body.innerHTML = '';
});

describe('CleanConfirmSheet', () => {
  it('lists only the Check first items, with plain words and two buttons', () => {
    const wrapper = open([item('build', 'regenerable'), item('archives', 'user_data')]);
    expect(wrapper.get('[role="dialog"] h2').text()).toBe('Check these before they go to Trash');
    expect(wrapper.findAll('[data-testid="check-first"] li').map((li) => li.text())).toEqual([
      'archives~100 MB',
    ]);
    const dialog = wrapper.get('[role="dialog"]');
    expect(dialog.find('input').exists()).toBe(false);
    expect(dialog.findAll('button').map((b) => b.text())).toEqual(['Cancel', 'Move to Trash']);
    expect(dialog.text()).not.toMatch(/plan|approv|code|polic/i);
  });

  it('confirms with one click and cancels with Cancel or Escape', async () => {
    const wrapper = open([item('archives', 'user_data')]);
    await wrapper.get('[data-action="confirm"]').trigger('click');
    expect(wrapper.emitted('confirm')).toHaveLength(1);

    await wrapper.get('[data-action="cancel"]').trigger('click');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(wrapper.emitted('cancel')).toHaveLength(2);
  });
});
