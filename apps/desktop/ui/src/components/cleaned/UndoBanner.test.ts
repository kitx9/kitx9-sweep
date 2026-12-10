import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), Channel: class {} }));

import { invoke } from '@tauri-apps/api/core';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { currentLang } from '../../i18n';
import UndoBanner from './UndoBanner.vue';

const flow = useCleanFlow();
const mounted: VueWrapper[] = [];

const result = { run_id: 'run-7', moved_bytes: 2_000_000_000, item_count: 4, skipped: [], free_before: 0, free_after: 0 };

beforeEach(() => {
  currentLang.value = 'en';
  vi.mocked(invoke).mockReset();
  flow.reset();
});

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount();
});

function show() {
  const w = mount(UndoBanner);
  mounted.push(w);
  return w;
}

describe('UndoBanner', () => {
  it('is hidden until a clean has run', () => {
    expect(show().find('[data-part="undo-banner"]').exists()).toBe(false);
  });

  it('offers Undo after a clean and puts the items back', async () => {
    flow.setResult(result);
    const w = show();
    expect(w.get('[data-part="undo-banner-text"]').text()).toContain('moved to Trash');
    vi.mocked(invoke).mockResolvedValue({ restored_count: 4, gone_count: 0, not_undoable_count: 0, skipped_count: 0, failed_count: 0 });
    await w.get('[data-action="banner-undo"]').trigger('click');
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('undo', { runId: 'run-7' });
    expect(w.get('[data-part="undo-banner-restored"]').text()).toBe('Restored 4 items back to their original location.');
    expect(w.find('[data-action="banner-undo"]').exists()).toBe(false);
  });

  it('can be dismissed, and says so when the undo fails', async () => {
    flow.setResult(result);
    const w = show();
    vi.mocked(invoke).mockRejectedValue({ code: 'io', message: 'No access' });
    await w.get('[data-action="banner-undo"]').trigger('click');
    await flushPromises();
    expect(w.get('[data-part="undo-banner-error"]').text()).toContain('No access');

    await w.get('[data-action="banner-dismiss"]').trigger('click');
    expect(w.find('[data-part="undo-banner"]').exists()).toBe(false);
  });
});
