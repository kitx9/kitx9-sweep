import { mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ConsumerItem } from '../../api/consumer';

// "Show in Finder" asks the backend whether the path is still there.
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => true) }));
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
  const names = (wrapper: VueWrapper) =>
    wrapper.findAll('[data-testid="check-first"] li [data-testid="name"]').map((n) => n.text());

  it('asks about the Check first items, in plain words, and says what goes with them', () => {
    const wrapper = open([item('build', 'regenerable'), item('cache', 'redownload'), item('archives', 'user_data')]);
    expect(wrapper.get('[role="dialog"] h2').text()).toBe('Move 1 item you should check?');
    expect(names(wrapper)).toEqual(['archives']);
    const row = wrapper.get('[data-testid="check-first"] li');
    expect(row.get('[data-testid="path"]').text()).toBe('/Users/u/Library/archives');
    expect(row.get('[data-testid="size"]').text()).toBe('~100 MB');
    expect(row.get('[data-action="reveal"]').text()).toMatch(/^Show in /);
    expect(wrapper.get('[data-testid="with-others"]').text()).toBe('With 2 other items, ~300 MB goes to Trash.');
    const dialog = wrapper.get('[role="dialog"]');
    expect(dialog.find('input').exists()).toBe(false);
    expect(dialog.text()).toContain('This may hold files you want to keep.');
    expect(dialog.text()).not.toMatch(/\bplan\b|approv|code|polic/i);
  });

  it('counts several Check first items and leaves the others line out when there are none', () => {
    const wrapper = open([item('archives', 'user_data'), item('backups', 'user_data')]);
    expect(wrapper.get('h2').text()).toBe('Move 2 items you should check?');
    expect(names(wrapper)).toEqual(['archives', 'backups']);
    expect(wrapper.find('[data-testid="with-others"]').exists()).toBe(false);
  });

  it('has Move to Trash as the default button, and no red', () => {
    const wrapper = open([item('archives', 'user_data')]);
    const confirm = wrapper.get('[data-action="confirm"]');
    expect(confirm.text()).toBe('Move to Trash');
    expect(confirm.attributes('data-variant')).toBe('primary');
    expect(confirm.attributes('data-autofocus')).toBeDefined();
    expect(wrapper.find('[data-variant="danger"]').exists()).toBe(false);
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
