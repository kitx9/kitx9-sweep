import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { ConsumerItem, DiskSpace } from '../../api/consumer';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), Channel: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { currentLang } from '../../i18n';
import viCatalog from '../../i18n/vi.json';
import SmartScanView from './SmartScanView.vue';

function sampleItem(): ConsumerItem {
  return {
    schema: 'kitx9-sweep/item@3',
    id: 'item-1',
    rule: 'node.npm-cache',
    title: 'npm cache',
    consequence: 'Packages re-download when needed.',
    category: 'node',
    risk: 'redownload',
    bytes_logical: 500_000_000,
    bytes_reclaimable: 500_000_000,
    estimate: true,
    path: '/Users/demo/.npm',
    reason: 'npm cache',
    cost: 're-downloads',
    selected: true,
    plannable: true,
    contains_protected: false,
    held_by: [],
  };
}

async function mountView() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/scanning', component: { template: '<div />' } },
      { path: '/results', component: { template: '<div />' } },
    ],
  });
  await router.push('/');
  await router.isReady();
  const wrapper = mount(SmartScanView, { global: { plugins: [router] } });
  await flushPromises();
  return { wrapper, router };
}

describe('SmartScanView', () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    currentLang.value = 'en';
    const flow = useCleanFlow();
    flow.reset();
    flow.setDisk(null);
  });

  afterEach(() => {
    currentLang.value = 'en';
  });

  /** Answers `disk_space` and `overview`. */
  function backend(disk: DiskSpace, latestScan: { created_at: number; bytes: number } | null = null) {
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === 'overview') {
        return {
          latest_scan: latestScan && {
            created_at: latestScan.created_at,
            totals: { items: 1, bytes_logical: latestScan.bytes, bytes_reclaimable: latestScan.bytes, estimate: true },
          },
        };
      }
      return disk;
    });
  }

  const disk: DiskSpace = {
    mount: '/',
    free_bytes: 118_000_000_000,
    total_bytes: 494_000_000_000,
  };

  it('leads with the disk and four highlight cards, Project builds marked new', async () => {
    backend(disk);

    const { wrapper } = await mountView();

    expect(invoke).toHaveBeenCalledWith('disk_space');
    // The window toolbar names the screen: no second heading here.
    expect(wrapper.find('h1').exists()).toBe(false);
    const cards = wrapper.findAll('[data-part="highlights"] li');
    expect(cards.map((c) => c.attributes('data-highlight'))).toEqual(['caches', 'builds', 'projects', 'logs']);
    expect(cards[2]!.text()).toContain('Project builds');
    expect(cards[2]!.get('[data-part="new-badge"]').text()).toBe('New');
    expect(wrapper.findAll('[data-part="new-badge"]')).toHaveLength(1);
    const card = wrapper.get('[data-part="disk-space"]');
    expect(card.get('h2').text()).toBe('This disk');
    expect(card.get('[data-part="disk-free"]').text()).toBe('118 GB free of 494 GB');
    expect(useCleanFlow().state.disk).toEqual(disk);
  });

  it('shows what the last scan found as part of the used space', async () => {
    backend(disk, { created_at: Date.now() - 2 * 86_400_000 - 1000, bytes: 41_200_000_000 });

    const { wrapper } = await mountView();

    const legend = wrapper.findAll('[data-part="disk-legend"] li').map((li) => li.text());
    expect(legend).toEqual([
      'Used 376 GB',
      'of which cleanable at last scan ~41.2 GB (2 days ago)',
      'Free 118 GB',
    ]);
    // The two segments add up to the used share of the disk.
    expect(wrapper.get('[data-segment="used"]').attributes('style')).toContain('67.8%');
    expect(wrapper.get('[data-segment="cleanable"]').attributes('style')).toContain('8.3%');
  });

  it('has no cleanable segment before the first scan', async () => {
    backend(disk);

    const { wrapper } = await mountView();

    expect(wrapper.find('[data-segment="cleanable"]').exists()).toBe(false);
    expect(wrapper.findAll('[data-part="disk-legend"] li')).toHaveLength(2);
  });

  it('names a drive by its letter', async () => {
    backend({ ...disk, mount: 'C:\\' });

    const { wrapper } = await mountView();

    expect(wrapper.get('[data-part="disk-space"] h2').text()).toBe('C:\\');
  });

  it('hides the disk card gracefully when diskSpace fails', async () => {
    vi.mocked(invoke).mockRejectedValue(new Error('disk unavailable'));

    const { wrapper } = await mountView();

    expect(wrapper.find('[data-part="disk-space"]').exists()).toBe(false);
    expect(wrapper.find('[role="alert"]').exists()).toBe(false);
    expect(wrapper.find('[data-action="scan"]').exists()).toBe(true);
    expect(useCleanFlow().state.disk).toBeNull();
  });

  it('resets flow state, sets phase to scanning and navigates to /scanning on Scan click', async () => {
    vi.mocked(invoke).mockResolvedValue({
      mount: 'Macintosh HD',
      free_bytes: 65_500_000_000,
      total_bytes: 530_000_000_000,
    } satisfies DiskSpace);

    const flow = useCleanFlow();
    flow.setItems([sampleItem()]);
    flow.setProgress({ done: 4, total: 4, current_label: 'Logs', found_bytes: 500_000_000 });
    flow.setError('previous error');
    flow.setPhase('results');

    const { wrapper, router } = await mountView();

    await wrapper.get('[data-action="scan"]').trigger('click');
    await flushPromises();

    expect(flow.state.phase).toBe('scanning');
    expect(flow.state.items).toEqual([]);
    expect(flow.state.included.size).toBe(0);
    expect(flow.state.progress).toBeNull();
    expect(flow.state.result).toBeNull();
    expect(flow.state.error).toBeNull();
    expect(router.currentRoute.value.path).toBe('/scanning');
  });

  it('shows a See last results link only when phase is results', async () => {
    vi.mocked(invoke).mockResolvedValue({
      mount: 'Macintosh HD',
      free_bytes: 65_500_000_000,
      total_bytes: 530_000_000_000,
    } satisfies DiskSpace);

    const flow = useCleanFlow();
    const { wrapper: idleWrapper } = await mountView();
    expect(idleWrapper.find('[data-action="last-results"]').exists()).toBe(false);

    flow.setItems([sampleItem()]);
    flow.setPhase('results');

    const { wrapper, router } = await mountView();
    const link = wrapper.get('[data-action="last-results"]');
    expect(link.text()).toBe('See last results');
    expect(link.attributes('href')).toBe('/results');

    await link.trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.path).toBe('/results');
    expect(flow.state.items).toHaveLength(1);
  });

  it('renders Vietnamese strings when language is vi', async () => {
    currentLang.value = 'vi';
    vi.mocked(invoke).mockResolvedValue({
      mount: 'Macintosh HD',
      free_bytes: 65_500_000_000,
      total_bytes: 530_000_000_000,
    } satisfies DiskSpace);

    const flow = useCleanFlow();
    flow.setPhase('results');

    const { wrapper } = await mountView();

    expect(wrapper.get('[data-part="intro"]').text()).toBe(viCatalog.smartScan.subtitle);
    expect(wrapper.get('[data-action="scan"]').text()).toBe(viCatalog.smartScan.scanButton);
    expect(wrapper.get('[data-action="last-results"]').text()).toBe(
      viCatalog.smartScan.seeLastResults,
    );
    expect(wrapper.get('[data-part="disk-space"]').text()).toContain('Macintosh HD');
    expect(wrapper.get('[data-part="disk-space"]').text()).toContain('65.5 GB');
    expect(wrapper.get('[data-highlight="projects"]').text()).toContain(viCatalog.smartScan.highlights.projects);
    expect(wrapper.get('[data-part="disk-space"]').text()).toContain('530 GB');
  });
});
