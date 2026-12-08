import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { DesktopPlanView } from '../api/plans';

vi.mock('../api/plans', () => ({
  listPlans: vi.fn(),
  getPlan: vi.fn(),
}));

import { getPlan, listPlans } from '../api/plans';
import { useCurrentPlan } from '../composables/useCurrentPlan';
import ApprovePage from './ApprovePage.vue';
import PlanPage from './PlanPage.vue';

const NOW = Date.UTC(2026, 11, 6, 12, 0, 0);
const HOUR_MS = 3_600_000;

function makeRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/advanced/plan', name: 'plan', component: PlanPage },
      { path: '/advanced/approve', name: 'approve', component: ApprovePage },
      { path: '/advanced/scan', name: 'scan', component: { template: '<div />' } },
      { path: '/advanced/runs', name: 'runs', component: { template: '<div />' } },
    ],
  });
}

const pendingHash = 'a1b2c3d4e5f6' + '0'.repeat(52);
const expiredHash = 'f6e5d4c3b2a1' + '1'.repeat(52);
const appliedHash = '112233445566' + '2'.repeat(52);

const pendingPlan: DesktopPlanView = {
  schema: 'kitx9-sweep/plan-view@3',
  plan_hash: pendingHash,
  confirmation_code: 'A1B2',
  created_at: NOW - HOUR_MS,
  expires_at: NOW + 23 * HOUR_MS,
  status: 'pending',
  home_dir: '/home/alice',
  totals: {
    items: 2,
    bytes_logical: 16_384,
    bytes_reclaimable: 12_288,
    estimate: true,
  },
  items: [
    {
      schema: 'kitx9-sweep/item@3',
      id: 'trash-1',
      path: '/home/alice/.cache/go-build',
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
      action: { kind: 'trash' },
      undoable: true,
    },
    {
      schema: 'kitx9-sweep/item@3',
      id: 'native-1',
      path: '/home/alice/.local/share/pnpm/store',
      category: 'node',
      risk: 'redownload',
      bytes_logical: 12_288,
      bytes_reclaimable: 8192,
      estimate: true,
      reason: 'Unused pnpm store packages',
      cost: 'Packages will be re-downloaded if needed',
      rule: 'node.pnpm-store',
      held_by: [],
      selected: true,
      plannable: true,
      action: { kind: 'native_command', program: 'pnpm', args: ['store', 'prune'] },
      undoable: false,
    },
  ],
};

const expiredPlan: DesktopPlanView = {
  schema: 'kitx9-sweep/plan-view@3',
  plan_hash: expiredHash,
  confirmation_code: 'F6E5',
  created_at: NOW - 26 * HOUR_MS,
  expires_at: NOW - 2 * HOUR_MS,
  status: 'expired',
  home_dir: '/home/alice',
  totals: {
    items: 1,
    bytes_logical: 2048,
    bytes_reclaimable: 2048,
    estimate: false,
  },
  items: [
    {
      schema: 'kitx9-sweep/item@3',
      id: 'dl-1',
      path: '/home/alice/Downloads/old.zip',
      category: 'downloads',
      risk: 'user_data',
      bytes_logical: 2048,
      bytes_reclaimable: 2048,
      estimate: false,
      reason: 'Old download',
      cost: null,
      rule: 'downloads.old',
      held_by: [],
      selected: true,
      plannable: true,
      action: { kind: 'trash' },
      undoable: true,
    },
  ],
};

const appliedPlan: DesktopPlanView = {
  schema: 'kitx9-sweep/plan-view@3',
  plan_hash: appliedHash,
  confirmation_code: '1122',
  created_at: NOW - 30 * HOUR_MS,
  expires_at: NOW - 6 * HOUR_MS,
  status: 'applied',
  home_dir: '/home/alice',
  totals: {
    items: 1,
    bytes_logical: 1024,
    bytes_reclaimable: 1024,
    estimate: false,
  },
  items: [],
};

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
  vi.mocked(listPlans).mockReset();
  vi.mocked(getPlan).mockReset();
  useCurrentPlan().setCurrentPlanHash(null);
});

afterEach(() => {
  vi.useRealTimers();
});

describe('PlanPage', () => {
  it('lists saved plans with short hash, relative expiry, status chips, and selects the newest', async () => {
    vi.mocked(listPlans).mockResolvedValue([pendingPlan, expiredPlan, appliedPlan]);
    vi.mocked(getPlan).mockResolvedValue(pendingPlan);

    const router = makeRouter();
    await router.push('/advanced/plan');
    await router.isReady();

    const wrapper = mount(PlanPage, { global: { plugins: [router] } });
    await flushPromises();

    expect(listPlans).toHaveBeenCalledTimes(1);
    expect(getPlan).toHaveBeenCalledWith(pendingHash);

    const text = wrapper.text();
    expect(text).toContain('a1b2c3d4e5f6');
    expect(text).toContain('f6e5d4c3b2a1');
    expect(text).toContain('112233445566');
    expect(text).toContain('Pending approval');
    expect(text).toContain('Expired');
    expect(text).toContain('Applied');
    expect(text).toContain('in 23 h');
    expect(text).toContain('1 h ago');
    expect(text).toContain('expired 2 h ago');
    expect(text).toContain('~12.0 KiB');
    expect(text).toContain('2 items');
    expect(text).not.toContain('Delete');
  });

  it('orders non-undoable native command items first with a clear marker and ~ paths', async () => {
    vi.mocked(listPlans).mockResolvedValue([pendingPlan]);
    vi.mocked(getPlan).mockResolvedValue(pendingPlan);

    const router = makeRouter();
    await router.push('/advanced/plan');
    await router.isReady();

    const wrapper = mount(PlanPage, { global: { plugins: [router] } });
    await flushPromises();

    const rows = wrapper.findAll('[data-testid="plan-item"]');
    expect(rows).toHaveLength(2);
    // Native command (not undoable) must come first even though it was second in plan.items.
    expect(rows[0]?.text()).toContain('~/.local/share/pnpm/store');
    expect(rows[0]?.text()).toContain('Not undoable');
    expect(rows[0]?.text()).toContain('pnpm store prune');
    expect(rows[0]?.text()).toContain('~8.0 KiB');
    expect(rows[0]?.text()).toContain('Unused pnpm store packages');
    expect(rows[0]?.text()).toContain('Packages will be re-downloaded if needed');

    expect(rows[1]?.text()).toContain('~/.cache/go-build');
    expect(rows[1]?.text()).not.toContain('Not undoable');
    expect(rows[1]?.text()).toContain('4.0 KiB');
    expect(rows[1]?.text()).toContain('Go build cache');
    expect(rows[1]?.text()).toContain('Next build recompiles');
  });

  it('selects another plan on click and hides Review and approve on expired plans', async () => {
    vi.mocked(listPlans).mockResolvedValue([pendingPlan, expiredPlan]);
    vi.mocked(getPlan).mockImplementation(async (hash) =>
      hash === expiredHash ? expiredPlan : pendingPlan,
    );

    const router = makeRouter();
    await router.push('/advanced/plan');
    await router.isReady();

    const wrapper = mount(PlanPage, { global: { plugins: [router] } });
    await flushPromises();

    expect(
      wrapper.findAll('button').some((b) => b.text() === 'Review and approve'),
    ).toBe(true);

    const expiredBtn = wrapper
      .findAll('aside button')
      .find((b) => b.text().includes('f6e5d4c3b2a1'));
    await expiredBtn?.trigger('click');
    await flushPromises();

    expect(getPlan).toHaveBeenCalledWith(expiredHash);
    expect(wrapper.text()).toContain('~/Downloads/old.zip');
    expect(
      wrapper.findAll('button').some((b) => b.text() === 'Review and approve'),
    ).toBe(false);
  });

  it('selects the plan from route query hash when arriving from Scan', async () => {
    vi.mocked(listPlans).mockResolvedValue([pendingPlan, expiredPlan]);
    vi.mocked(getPlan).mockResolvedValue(expiredPlan);

    const router = makeRouter();
    await router.push({ name: 'plan', query: { hash: expiredHash } });
    await router.isReady();

    const wrapper = mount(PlanPage, { global: { plugins: [router] } });
    await flushPromises();

    expect(getPlan).toHaveBeenCalledWith(expiredHash);
    expect(wrapper.text()).toContain('~/Downloads/old.zip');
  });

  it('navigates to Approve page with the plan hash when Review and approve is clicked', async () => {
    vi.mocked(listPlans).mockResolvedValue([pendingPlan]);
    vi.mocked(getPlan).mockResolvedValue(pendingPlan);

    const router = makeRouter();
    await router.push('/advanced/plan');
    await router.isReady();

    const wrapper = mount(PlanPage, { global: { plugins: [router] } });
    await flushPromises();

    const approveBtn = wrapper
      .findAll('button')
      .find((b) => b.text() === 'Review and approve');
    expect(approveBtn).toBeDefined();
    await approveBtn?.trigger('click');
    await flushPromises();

    expect(router.currentRoute.value.name).toBe('approve');
    expect(router.currentRoute.value.query.hash).toBe(pendingHash);
  });

  it('refreshes the plan list and selected plan when Refresh is clicked', async () => {
    vi.mocked(listPlans).mockResolvedValue([pendingPlan]);
    vi.mocked(getPlan).mockResolvedValue(pendingPlan);

    const router = makeRouter();
    await router.push('/advanced/plan');
    await router.isReady();

    const wrapper = mount(PlanPage, { global: { plugins: [router] } });
    await flushPromises();

    const refreshBtn = wrapper.findAll('button').find((b) => b.text() === 'Refresh');
    await refreshBtn?.trigger('click');
    await flushPromises();

    expect(listPlans).toHaveBeenCalledTimes(2);
    expect(getPlan).toHaveBeenCalledTimes(2);
  });

  it('renders empty and error states', async () => {
    vi.mocked(listPlans).mockResolvedValue([]);
    const router = makeRouter();
    await router.push('/advanced/plan');
    await router.isReady();

    const emptyWrapper = mount(PlanPage, { global: { plugins: [router] } });
    await flushPromises();
    expect(emptyWrapper.text()).toContain('No saved plans yet.');
    const scanBtn = emptyWrapper.findAll('button').find((b) => b.text() === 'Go to Scan');
    await scanBtn?.trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.name).toBe('scan');

    vi.mocked(listPlans).mockRejectedValue({
      schema: 'kitx9-sweep/error@3',
      code: 'internal',
      exit_code: 1,
      message: 'State directory unavailable',
    });
    const errWrapper = mount(PlanPage, { global: { plugins: [router] } });
    await flushPromises();
    expect(errWrapper.text()).toContain('Could not load saved plans');
    expect(errWrapper.text()).toContain('State directory unavailable (internal)');
  });

  it('dims expired plans and says a new plan is needed', async () => {
    vi.mocked(listPlans).mockResolvedValue([expiredPlan]);
    vi.mocked(getPlan).mockResolvedValue(expiredPlan);
    const router = makeRouter();
    await router.push('/advanced/plan');
    await router.isReady();
    const wrapper = mount(PlanPage, { global: { plugins: [router] } });
    await flushPromises();
    expect(wrapper.find('[role="status"]').text()).toContain('A new plan is needed');
    expect(wrapper.findAll('button').some((b) => b.text() === 'Review and approve')).toBe(false);
    expect(wrapper.findAll('button').some((b) => b.text() === 'View in Runs')).toBe(false);
  });

  it('links applied plans to the runs page and collapses item groups', async () => {
    const applied = { ...appliedPlan, items: expiredPlan.items };
    vi.mocked(listPlans).mockResolvedValue([applied]);
    vi.mocked(getPlan).mockResolvedValue(applied);
    const router = makeRouter();
    await router.push('/advanced/plan');
    await router.isReady();
    const wrapper = mount(PlanPage, { global: { plugins: [router] } });
    await flushPromises();

    expect(wrapper.findAll('[data-testid="plan-item"]')).toHaveLength(1);
    await wrapper.find('button[aria-expanded]').trigger('click');
    expect(wrapper.findAll('[data-testid="plan-item"]')).toHaveLength(0);

    const link = wrapper.findAll('button').find((b) => b.text() === 'View in Runs');
    await link?.trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.name).toBe('runs');
  });
});
