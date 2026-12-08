import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { ConsumerItem } from '../../api/consumer';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), Channel: class {} }));

import { invoke } from '@tauri-apps/api/core';
import { useCleanFlow } from '../../composables/useCleanFlow';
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

const safe = item('build', 'regenerable');
const risky = item('archives', 'user_data');
const cleanResult = { run_id: 'run-1', moved_bytes: 0, item_count: 0, skipped: [], free_before: 0, free_after: 0 };

const flow = useCleanFlow();
const mounted: VueWrapper[] = [];

async function open(items: ConsumerItem[]) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { render: () => null } },
      { path: '/cleaned', component: { render: () => null } },
    ],
  });
  const wrapper = mount(CleanConfirmSheet, {
    props: { items },
    global: { plugins: [router] },
  });
  mounted.push(wrapper);
  return wrapper;
}

/** The Clean button: the second button of the sheet, after Cancel. */
function cleanButton(wrapper: VueWrapper) {
  return wrapper.get('[role="dialog"]').findAll('button')[1]!;
}

beforeEach(() => {
  currentLang.value = 'en';
  vi.mocked(invoke).mockReset();
  flow.reset();
  flow.setPhase('results');
});

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount();
  document.body.innerHTML = '';
});

describe('CleanConfirmSheet', () => {
  it('lists the Check first items of the selection and waits for the tick before cleaning', async () => {
    vi.mocked(invoke).mockResolvedValue(cleanResult);
    const wrapper = await open([safe, risky]);
    const listed = wrapper.findAll('[data-testid="check-first"] li').map((li) => li.text());
    expect(listed).toEqual(['archives~100 MB']);
    const clean = cleanButton(wrapper);

    await clean.trigger('click');
    expect(invoke).not.toHaveBeenCalled();

    await wrapper.get('[data-testid="check-first"] input').setValue(true);
    expect(clean.attributes('disabled')).toBeUndefined();
    await wrapper.get('[data-testid="check-first"] input').setValue(false);
    expect(clean.attributes('disabled')).toBeDefined();

    await wrapper.get('[data-testid="check-first"] input').setValue(true);
    await clean.trigger('click');
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('clean_selected', {
      itemIds: ['build', 'archives'],
      confirmedCheckFirst: true,
    });
  });

  it('asks for nothing extra when the selection has no Check first item', async () => {
    vi.mocked(invoke).mockResolvedValue(cleanResult);
    const wrapper = await open([safe]);
    expect(wrapper.get('[role="dialog"] h2').text()).toBe('Move ~100 MB (1 item) to Trash?');
    expect(wrapper.find('[data-testid="check-first"]').exists()).toBe(false);

    await cleanButton(wrapper).trigger('click');
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('clean_selected', { itemIds: ['build'], confirmedCheckFirst: false });
  });

  it('closes on Escape, but not while the clean runs', async () => {
    // The executor form: `lib` is ES2022 here, which has no `Promise.withResolvers`.
    let finish!: (value: typeof cleanResult) => void;
    vi.mocked(invoke).mockReturnValue(new Promise<typeof cleanResult>((resolve) => (finish = resolve)));
    const wrapper = await open([safe]);

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(wrapper.emitted('cancel')).toHaveLength(1);

    await cleanButton(wrapper).trigger('click');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(wrapper.emitted('cancel')).toHaveLength(1);

    finish(cleanResult);
    await flushPromises();
    expect(wrapper.emitted('done')).toHaveLength(1);
    expect(flow.state.phase).toBe('cleaned');
  });
});
