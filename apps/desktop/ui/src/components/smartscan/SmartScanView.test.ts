import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { ConsumerItem, DiskSpace } from '../../api/consumer';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), Channel: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { useCleanFlow } from '../../composables/useCleanFlow';
import { toolbarTextFor } from '../../composables/useToolbar';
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

const mounted: { unmount: () => void }[] = [];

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
  mounted.push(wrapper);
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
    while (mounted.length) mounted.pop()!.unmount();
    currentLang.value = 'en';
  });

  /** Answers `disk_space`, `overview` and `last_scan`. */
  function backend(
    disk: DiskSpace,
    latestScan: { created_at: number; bytes: number } | null = null,
    items: ConsumerItem[] = [],
  ) {
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === 'overview') {
        return {
          latest_scan: latestScan && {
            created_at: latestScan.created_at,
            totals: { items: 1, bytes_logical: latestScan.bytes, bytes_reclaimable: latestScan.bytes, estimate: true },
          },
        };
      }
      if (command === 'last_scan') {
        return { items };
      }
      return disk;
    });
  }

  const disk: DiskSpace = {
    mount: '/',
    free_bytes: 118_000_000_000,
    total_bytes: 494_000_000_000,
  };

  function rowTexts(wrapper: Awaited<ReturnType<typeof mountView>>['wrapper']) {
    return wrapper
      .findAll('[data-part="categories"] li')
      .map((li) => [li.attributes('data-category'), li.get('[data-part="category-status"]').text()]);
  }

  it('shows one calm column: the disk, the Scan button and what gets scanned', async () => {
    backend(disk);

    const { wrapper } = await mountView();

    expect(invoke).toHaveBeenCalledWith('disk_space');
    // The window toolbar names the screen: no second heading here.
    expect(wrapper.find('h1').exists()).toBe(false);
    const card = wrapper.get('[data-part="disk-space"]');
    expect(card.get('h2').text()).toBe('This disk');
    expect(card.get('[data-part="disk-free"]').text()).toBe('118 GB available of 494 GB');
    expect(wrapper.get('[data-action="scan"]').text()).toBe('Scan');
    expect(wrapper.get('[data-part="scan-orb"]').attributes('data-state')).toBe('idle');
    expect(wrapper.find('[role="progressbar"]').exists()).toBe(false);
    expect(wrapper.get('[data-part="categories"] h2').text()).toBe('What Smart Scan looks at');
    expect(useCleanFlow().state.disk).toEqual(disk);
  });

  it('says so before the first scan, with no sizes', async () => {
    backend(disk);

    const { wrapper } = await mountView();

    expect(toolbarTextFor('').subtitle).toBe('Not scanned yet');
    expect(wrapper.get('[data-part="scan-hint"]').text()).toBe(
      'Press Scan to see what you can clean. Nothing changes until you press Clean.',
    );
    expect(rowTexts(wrapper)).toEqual([
      ['caches', ''],
      ['builds', ''],
      ['projects', ''],
      ['logs', ''],
    ]);
    expect(invoke).not.toHaveBeenCalledWith('last_scan');
    expect(wrapper.find('[data-segment="cleanable"]').exists()).toBe(false);
    expect(wrapper.findAll('[data-part="disk-legend"] li')).toHaveLength(2);
  });

  it('shows what the last scan found, on the disk bar and on each row', async () => {
    backend(disk, { created_at: Date.now() - 2 * 86_400_000 - 1000, bytes: 41_200_000_000 }, [
      { ...sampleItem(), category: 'node', bytes_reclaimable: 3_000_000_000 },
      { ...sampleItem(), category: 'browser', bytes_reclaimable: 1_000_000_000 },
      { ...sampleItem(), category: 'xcode', bytes_reclaimable: 7_360_000_000, estimate: false },
      { ...sampleItem(), category: 'project_build', bytes_reclaimable: 6_130_000_000 },
    ]);

    const { wrapper } = await mountView();

    expect(toolbarTextFor('').subtitle).toMatch(/^Last scan on /);
    const legend = wrapper.findAll('[data-part="disk-legend"] li').map((li) => li.text());
    expect(legend).toEqual(['Used 376 GB', '~41.2 GB to clean at last scan (2 days ago)', 'Available 118 GB']);
    // The two segments add up to the used share of the disk.
    expect(wrapper.get('[data-segment="used"]').attributes('style')).toContain('67.8%');
    expect(wrapper.get('[data-segment="cleanable"]').attributes('style')).toContain('8.3%');
    expect(rowTexts(wrapper)).toEqual([
      ['caches', '~4 GB last time'],
      ['builds', '7.36 GB last time'],
      ['projects', '~6.13 GB last time'],
      ['logs', 'Nothing last time'],
    ]);
  });

  it('adds an Other files row only when the last scan found some', async () => {
    backend(disk, { created_at: Date.now(), bytes: 500_000_000 }, [{ ...sampleItem(), category: 'downloads' }]);

    const { wrapper } = await mountView();

    expect(toolbarTextFor('').subtitle).toMatch(/^Last scan today at \d\d:\d\d$/);
    expect(rowTexts(wrapper).at(-1)).toEqual(['other', '~500 MB last time']);
  });

  it('scans on Command-R', async () => {
    backend(disk);
    const { router } = await mountView();

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'r', metaKey: true }));
    await flushPromises();

    expect(router.currentRoute.value.path).toBe('/scanning');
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

    expect(wrapper.get('[data-part="categories"] h2').text()).toBe(viCatalog.smartScan.looksAt);
    expect(wrapper.get('[data-action="scan"]').text()).toBe(viCatalog.smartScan.scanButton);
    expect(wrapper.get('[data-action="last-results"]').text()).toBe(
      viCatalog.smartScan.seeLastResults,
    );
    expect(wrapper.get('[data-part="disk-space"]').text()).toContain('Macintosh HD');
    expect(wrapper.get('[data-part="disk-space"]').text()).toContain('65.5 GB');
    expect(wrapper.get('[data-category="projects"]').text()).toContain(viCatalog.smartScan.categories.projects);
    expect(wrapper.get('[data-part="disk-space"]').text()).toContain('530 GB');
  });
});
