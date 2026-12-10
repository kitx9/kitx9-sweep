import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), Channel: class {} }));

import { invoke } from '@tauri-apps/api/core';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { currentLang } from '../../i18n';
import UndoToast from './UndoToast.vue';

const flow = useCleanFlow();
const mounted: VueWrapper[] = [];

const result = { run_id: 'run-7', moved_bytes: 2_000_000_000, item_count: 4, skipped: [], free_before: 0, free_after: 0 };
const restored = { restored_count: 4, gone_count: 0, not_undoable_count: 0, skipped_count: 0, failed_count: 0 };

beforeEach(() => {
  vi.useFakeTimers();
  currentLang.value = 'en';
  vi.mocked(invoke).mockReset();
  flow.reset();
});

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount();
  vi.useRealTimers();
});

function show() {
  const w = mount(UndoToast);
  mounted.push(w);
  return w;
}

function visible(w: VueWrapper): boolean {
  return w.find('[data-part="undo-toast"]').exists();
}

describe('UndoToast', () => {
  it('is hidden until a clean has run', () => {
    expect(visible(show())).toBe(false);
  });

  it('offers Undo after a clean and puts the items back', async () => {
    flow.setResult(result);
    const w = show();
    expect(w.get('[data-part="undo-toast-text"]').text()).toBe('~2 GB moved to Trash.');
    vi.mocked(invoke).mockResolvedValue(restored);
    await w.get('[data-action="toast-undo"]').trigger('click');
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('undo', { runId: 'run-7' });
    expect(w.get('[data-part="undo-toast-restored"]').text()).toBe('Restored 4 items.');
    expect(w.find('[data-action="toast-undo"]').exists()).toBe(false);
    // The Cleaned screen of the same clean hears about it.
    expect(flow.state.undoReport).toEqual(restored);

    await vi.advanceTimersByTimeAsync(3200);
    expect(visible(w)).toBe(false);
  });

  it('is still there after Done reset the flow', async () => {
    flow.setResult(result);
    flow.finish();
    const w = show();
    expect(flow.state.result).toBeNull();
    vi.mocked(invoke).mockResolvedValue(restored);
    await w.get('[data-action="toast-undo"]').trigger('click');
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('undo', { runId: 'run-7' });
  });

  it('leaves by itself after 8 seconds, without undoing anything', async () => {
    flow.setResult(result);
    const w = show();
    await vi.advanceTimersByTimeAsync(7999);
    expect(visible(w)).toBe(true);
    await vi.advanceTimersByTimeAsync(1);
    expect(visible(w)).toBe(false);
    expect(invoke).not.toHaveBeenCalled();
  });

  it('waits while the pointer or the keyboard is on it', async () => {
    flow.setResult(result);
    const w = show();
    await w.get('[data-part="undo-toast"]').trigger('mouseenter');
    await vi.advanceTimersByTimeAsync(20_000);
    expect(visible(w)).toBe(true);
    await w.get('[data-part="undo-toast"]').trigger('mouseleave');
    await w.get('[data-part="undo-toast"]').trigger('focusin');
    await vi.advanceTimersByTimeAsync(20_000);
    expect(visible(w)).toBe(true);
    await w.get('[data-part="undo-toast"]').trigger('focusout');
    await vi.advanceTimersByTimeAsync(8000);
    expect(visible(w)).toBe(false);
  });

  it('stays when something did not come back', async () => {
    flow.setResult(result);
    const w = show();
    vi.mocked(invoke).mockResolvedValue({ ...restored, restored_count: 3, failed_count: 1 });
    await w.get('[data-action="toast-undo"]').trigger('click');
    await flushPromises();
    await vi.advanceTimersByTimeAsync(20_000);
    expect(w.text()).toContain('1 item could not be restored.');
  });

  it('can be dismissed, and says so when the undo fails', async () => {
    flow.setResult(result);
    const w = show();
    vi.mocked(invoke).mockRejectedValue({ code: 'io', message: 'No access' });
    await w.get('[data-action="toast-undo"]').trigger('click');
    await flushPromises();
    expect(w.get('[data-part="undo-toast-error"]').text()).toContain('No access');
    await vi.advanceTimersByTimeAsync(20_000);
    expect(visible(w)).toBe(true);

    await w.get('[data-action="toast-dismiss"]').trigger('click');
    expect(visible(w)).toBe(false);
  });
});
