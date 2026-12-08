import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { ExplainView, PlanView, ScanView } from '../api/types.gen';

vi.mock('../api/scan', () => ({
  scan: vi.fn(),
  explain: vi.fn(),
}));

vi.mock('../api/plans', () => ({
  createPlan: vi.fn(),
}));

import { createPlan } from '../api/plans';
import { explain, scan } from '../api/scan';
import PlanPage from './PlanPage.vue';
import ScanPage from './ScanPage.vue';

function makeRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/advanced/scan', name: 'scan', component: ScanPage },
      { path: '/advanced/plan', name: 'plan', component: PlanPage },
    ],
  });
}

const sampleScan: ScanView = {
  schema: 'kitx9-sweep/scan@3',
  totals: {
    items: 3,
    bytes_logical: 15_000,
    bytes_reclaimable: 12_000,
    estimate: true,
  },
  items: [
    {
      schema: 'kitx9-sweep/item@3',
      id: 'go-1',
      path: '/home/u/.cache/go-build',
      category: 'go',
      risk: 'regenerable',
      bytes_logical: 4096,
      bytes_reclaimable: 4096,
      estimate: false,
      reason: 'Go build cache',
      cost: 'Next build recompiles',
      rule: 'go.build-cache',
      held_by: [],
      selected: true,
      plannable: true,
    },
    {
      schema: 'kitx9-sweep/item@3',
      id: 'dl-1',
      path: '/home/u/Downloads/old.zip',
      category: 'downloads',
      risk: 'user_data',
      bytes_logical: 8192,
      bytes_reclaimable: 8192,
      estimate: true,
      reason: 'Old download',
      cost: null,
      rule: 'downloads.old',
      held_by: [],
      selected: true, // even if true, user_data must never be preselected
      plannable: true,
    },
    {
      schema: 'kitx9-sweep/item@3',
      id: 'prot-1',
      path: '/home/u/.ssh',
      category: 'other',
      risk: 'protected',
      bytes_logical: 1024,
      bytes_reclaimable: 0,
      estimate: false,
      reason: 'Protected',
      cost: null,
      rule: 'other.ssh',
      held_by: [],
      selected: false,
      plannable: false,
      exclusion: { code: 'protected_risk', message: 'Protected risk: never part of a plan.' },
    },
  ],
};

beforeEach(() => {
  vi.mocked(scan).mockReset();
  vi.mocked(explain).mockReset();
  vi.mocked(createPlan).mockReset();
});

describe('ScanPage', () => {
  it('hides protected items and never preselects user_data', async () => {
    vi.mocked(scan).mockResolvedValue(sampleScan);
    const router = makeRouter();
    await router.push('/advanced/scan');
    await router.isReady();

    const wrapper = mount(ScanPage, { global: { plugins: [router] } });
    await flushPromises();

    expect(wrapper.text()).toContain('go-build');
    expect(wrapper.text()).toContain('old.zip');
    expect(wrapper.text()).not.toContain('.ssh');

    const checkboxes = wrapper.findAll('li input[type="checkbox"]');
    expect(checkboxes).toHaveLength(2);
    // Default sort is size desc: old.zip (8192) first, go-build (4096) second.
    expect((checkboxes[0]?.element as HTMLInputElement).checked).toBe(false);
    expect((checkboxes[1]?.element as HTMLInputElement).checked).toBe(true);
  });

  it('does not let the user tick an item with protected content', async () => {
    const archives = {
      ...sampleScan.items[1]!,
      id: 'arch-1',
      path: '/Users/u/Library/Developer/Xcode/Archives',
      bytes_reclaimable: 90_000,
      contains_protected: true,
      selected: false,
      plannable: false,
      exclusion: { code: 'contains_protected', message: 'Part of it is protected.' },
    };
    vi.mocked(scan).mockResolvedValue({
      ...sampleScan,
      items: [archives, sampleScan.items[0]!],
    });
    const router = makeRouter();
    await router.push('/advanced/scan');
    await router.isReady();

    const wrapper = mount(ScanPage, { global: { plugins: [router] } });
    await flushPromises();

    expect(wrapper.text()).toContain('Has protected files, never planned');
    // Archives is the largest item, so it sorts first.
    const box = wrapper.findAll('li input[type="checkbox"]')[0]!;
    expect((box.element as HTMLInputElement).disabled).toBe(true);
    await box.trigger('change');
    const createBtn = wrapper.findAll('button').find((b) => b.text().startsWith('Create plan'));
    vi.mocked(createPlan).mockRejectedValue(new Error('stop'));
    await createBtn?.trigger('click');
    await flushPromises();
    expect(createPlan).toHaveBeenCalledWith(['go-1']);
  });

  it('locks every item the engine would not plan and shows why', async () => {
    const young = {
      ...sampleScan.items[0]!,
      id: 'young-1',
      path: '/home/u/.cache/young',
      bytes_reclaimable: 90_000,
      // The scan selected it, but the engine would drop it from a plan.
      selected: true,
      plannable: false,
      exclusion: { code: 'min_age', message: "Modified more recently than the rule's minimum age." },
    };
    vi.mocked(scan).mockResolvedValue({
      ...sampleScan,
      items: [young, sampleScan.items[0]!],
    });
    const router = makeRouter();
    await router.push('/advanced/scan');
    await router.isReady();

    const wrapper = mount(ScanPage, { global: { plugins: [router] } });
    await flushPromises();

    expect(wrapper.find('[data-testid="scan-exclusion"]').text()).toContain('minimum age');
    // The locked item sorts first (largest) and is neither ticked nor tickable.
    const box = wrapper.findAll('li input[type="checkbox"]')[0]!;
    expect((box.element as HTMLInputElement).disabled).toBe(true);
    expect((box.element as HTMLInputElement).checked).toBe(false);
    await box.trigger('change');
    const createBtn = wrapper.findAll('button').find((b) => b.text().startsWith('Create plan'));
    vi.mocked(createPlan).mockRejectedValue(new Error('stop'));
    await createBtn?.trigger('click');
    await flushPromises();
    expect(createPlan).toHaveBeenCalledWith(['go-1']);
  });

  it('opens the explain panel when Explain is clicked', async () => {
    vi.mocked(scan).mockResolvedValue(sampleScan);
    const explainResult: ExplainView = {
      schema: 'kitx9-sweep/explain@3',
      path: '/home/u/.cache/go-build',
      item: sampleScan.items[0] ?? null,
      rule: 'go.build-cache',
      risk: 'regenerable',
      in_plan: false,
      plan_hash: null,
      reasons: [{ code: 'not_in_plan', message: 'Not in any saved plan' }],
    };
    vi.mocked(explain).mockResolvedValue(explainResult);

    const router = makeRouter();
    await router.push('/advanced/scan');
    await router.isReady();

    const wrapper = mount(ScanPage, { global: { plugins: [router] } });
    await flushPromises();

    const explainButtons = wrapper
      .findAll('button')
      .filter((b) => b.text() === 'Explain');
    await explainButtons[1]?.trigger('click');
    await flushPromises();

    expect(explain).toHaveBeenCalledWith('go-1');
    expect(wrapper.text()).toContain('Item details');
    expect(wrapper.text()).toContain('go.build-cache');
  });

  it('creates a plan and navigates to PlanPage with the hash', async () => {
    vi.mocked(scan).mockResolvedValue(sampleScan);
    const planResult: PlanView = {
      schema: 'kitx9-sweep/plan-view@3',
      plan_hash: 'a'.repeat(64),
      confirmation_code: 'AAAA',
      created_at: 1,
      expires_at: 2,
      items: [],
      totals: { items: 1, bytes_logical: 4096, bytes_reclaimable: 4096, estimate: false },
    };
    vi.mocked(createPlan).mockResolvedValue(planResult);

    const router = makeRouter();
    await router.push('/advanced/scan');
    await router.isReady();

    const wrapper = mount(ScanPage, { global: { plugins: [router] } });
    await flushPromises();

    const createBtn = wrapper
      .findAll('button')
      .find((b) => b.text().startsWith('Create plan'));
    await createBtn?.trigger('click');
    await flushPromises();

    expect(createPlan).toHaveBeenCalledWith(['go-1']);
    expect(router.currentRoute.value.name).toBe('plan');
    expect(router.currentRoute.value.query.hash).toBe('a'.repeat(64));
  });

  it('groups items per tool, largest group first, with a size summary', async () => {
    vi.mocked(scan).mockResolvedValue(sampleScan);
    const router = makeRouter();
    await router.push('/advanced/scan');
    await router.isReady();
    const wrapper = mount(ScanPage, { global: { plugins: [router] } });
    await flushPromises();

    const sections = wrapper.findAll('section[data-group]');
    expect(sections.map((s) => s.attributes('data-group'))).toEqual(['downloads', 'go']);
    expect(wrapper.find('[data-testid="scan-summary"]').text()).toContain('~');
  });

  it('group checkbox selects and clears only plannable items', async () => {
    const locked = {
      ...sampleScan.items[0]!,
      id: 'go-locked',
      path: '/home/u/.cache/go-locked',
      selected: false,
      plannable: false,
      exclusion: { code: 'min_age', message: 'Too young.' },
    };
    const free = {
      ...sampleScan.items[0]!,
      id: 'go-2',
      path: '/home/u/.cache/go-2',
      selected: false,
    };
    vi.mocked(scan).mockResolvedValue({
      ...sampleScan,
      items: [sampleScan.items[0]!, free, locked],
    });
    vi.mocked(createPlan).mockRejectedValue(new Error('stop'));
    const router = makeRouter();
    await router.push('/advanced/scan');
    await router.isReady();
    const wrapper = mount(ScanPage, { global: { plugins: [router] } });
    await flushPromises();

    const group = wrapper.find('[data-testid="group-checkbox"]');
    // go-1 starts selected, go-2 is not: partial. Ticking selects the rest.
    await group.trigger('change');
    const createBtn = () => wrapper.findAll('button').find((b) => b.text().startsWith('Create plan'))!;
    await createBtn().trigger('click');
    await flushPromises();
    expect(vi.mocked(createPlan).mock.calls[0]?.[0]?.slice().sort()).toEqual(['go-1', 'go-2']);

    // Ticking again clears the plannable items; the locked one was never in.
    await group.trigger('change');
    expect(createBtn().attributes('disabled')).toBeDefined();
  });

  it('collapses and expands a group with aria-expanded', async () => {
    vi.mocked(scan).mockResolvedValue(sampleScan);
    const router = makeRouter();
    await router.push('/advanced/scan');
    await router.isReady();
    const wrapper = mount(ScanPage, { global: { plugins: [router] } });
    await flushPromises();

    const toggle = wrapper.find('[data-group="go"] [data-testid="group-toggle"]');
    expect(toggle.attributes('aria-expanded')).toBe('true');
    expect(wrapper.find('[data-group="go"] ul').isVisible()).toBe(true);
    await toggle.trigger('click');
    expect(toggle.attributes('aria-expanded')).toBe('false');
    expect(wrapper.find('[data-group="go"] ul').attributes('style')).toContain('display: none');
    await toggle.trigger('click');
    expect(toggle.attributes('aria-expanded')).toBe('true');
  });

  it('dims a locked row with a lock icon and its reason, and Space toggles an open row', async () => {
    const locked = {
      ...sampleScan.items[0]!,
      id: 'go-locked',
      path: '/home/u/.cache/go-locked',
      selected: false,
      plannable: false,
      exclusion: { code: 'min_age', message: 'Too young.' },
    };
    vi.mocked(scan).mockResolvedValue({ ...sampleScan, items: [sampleScan.items[0]!, locked] });
    const router = makeRouter();
    await router.push('/advanced/scan');
    await router.isReady();
    const wrapper = mount(ScanPage, { global: { plugins: [router] } });
    await flushPromises();

    const rows = wrapper.findAll('li');
    const lockedRow = rows.find((r) => r.attributes('data-locked') === 'true')!;
    expect(lockedRow.classes()).toContain('opacity-60');
    expect(lockedRow.find('[data-testid="scan-lock"]').exists()).toBe(true);
    expect(lockedRow.text()).toContain('Too young.');
    await lockedRow.trigger('keydown', { key: ' ' });
    expect(wrapper.find('[data-testid="scan-summary"]').text()).toContain('1 selected');

    const openRow = rows.find((r) => r.attributes('data-locked') !== 'true')!;
    await openRow.trigger('keydown', { key: ' ' });
    expect(wrapper.find('[data-testid="scan-summary"]').text()).toContain('0 selected');
  });

  it('renders empty and error states', async () => {
    vi.mocked(scan).mockResolvedValue({
      schema: 'kitx9-sweep/scan@3',
      items: [],
      totals: { items: 0, bytes_logical: 0, bytes_reclaimable: 0, estimate: false },
    });
    const router = makeRouter();
    await router.push('/advanced/scan');
    await router.isReady();

    const emptyWrapper = mount(ScanPage, { global: { plugins: [router] } });
    await flushPromises();
    expect(emptyWrapper.text()).toContain('Nothing to clean was found.');

    vi.mocked(scan).mockRejectedValue({
      schema: 'kitx9-sweep/error@3',
      code: 'permission_denied',
      exit_code: 77,
      message: 'Full Disk Access required',
    });
    const errWrapper = mount(ScanPage, { global: { plugins: [router] } });
    await flushPromises();
    expect(errWrapper.text()).toContain('Scan failed');
    expect(errWrapper.text()).toContain('Full Disk Access required (permission_denied)');
  });
});
