import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { ApplyReport } from '../api/types.gen';

vi.mock('../api/plans', () => ({
  getPlan: vi.fn(),
  listPlans: vi.fn(),
  approvePlan: vi.fn(),
  applyPlan: vi.fn(),
}));
vi.mock('../api/approval', () => ({ approvalStatus: vi.fn() }));
vi.mock('../api/policy', () => ({ policyGaps: vi.fn() }));

import { approvalStatus } from '../api/approval';
import { policyGaps } from '../api/policy';
import { applyPlan, approvePlan, getPlan, listPlans, type DesktopPlanView } from '../api/plans';
import ApprovePage from './ApprovePage.vue';

const HASH = 'abcd1234ef567890'.repeat(4);

function plan(overrides: Partial<DesktopPlanView> = {}): DesktopPlanView {
  const item = {
    schema: 's',
    category: 'go' as const,
    bytes_logical: 100,
    bytes_reclaimable: 100,
    estimate: false,
    held_by: [],
    reason: 'r',
    rule: 'go.x',
    selected: true,
    plannable: true,
    action: { kind: 'trash' as const },
  };
  return {
    schema: 's',
    plan_hash: HASH,
    confirmation_code: 'ABCD',
    created_at: Date.now(),
    expires_at: Date.now() + 3_600_000,
    status: 'pending',
    totals: { items: 2, bytes_logical: 200, bytes_reclaimable: 200, estimate: false },
    items: [
      { ...item, id: 'a', path: '/safe', risk: 'regenerable', undoable: true },
      { ...item, id: 'b', path: '/risky', risk: 'user_data', undoable: false },
    ],
    ...overrides,
  };
}

async function mountPage(hash: string | null = HASH) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/advanced/approve', name: 'approve', component: ApprovePage },
      { path: '/advanced/runs', name: 'runs', component: { template: '<div />' } },
    ],
  });
  await router.push(hash ? { name: 'approve', query: { hash } } : { name: 'approve' });
  await router.isReady();
  const wrapper = mount(ApprovePage, { global: { plugins: [router] } });
  await flushPromises();
  return wrapper;
}

function cellValues(w: Awaited<ReturnType<typeof mountPage>>): string {
  return [0, 1, 2, 3]
    .map((i) => (w.get(`[data-testid="code-input-${i}"]`).element as HTMLInputElement).value)
    .join('');
}

async function typeCode(wrapper: Awaited<ReturnType<typeof mountPage>>, value: string) {
  for (let i = 0; i < value.length; i++) {
    await wrapper.get(`[data-testid="code-input-${i}"]`).setValue(value[i]);
  }
  await wrapper.get('form').trigger('submit');
  await flushPromises();
}

beforeEach(() => {
  vi.mocked(getPlan).mockReset().mockResolvedValue(plan());
  vi.mocked(listPlans).mockReset().mockResolvedValue([plan()]);
  vi.mocked(approvePlan).mockReset();
  vi.mocked(applyPlan).mockReset();
  vi.mocked(approvalStatus).mockReset().mockResolvedValue({ attempts_left: 3, locked: false });
  vi.mocked(policyGaps).mockReset().mockResolvedValue([]);
});

describe('ApprovePage', () => {
  it('shows no gaps box when auto-approve is simply off', async () => {
    vi.mocked(policyGaps).mockResolvedValue([{ code: 'policy_off', message: 'Auto-approve is off.' }]);
    const w = await mountPage();
    expect(w.find('[data-testid="policy-gaps"]').exists()).toBe(false);
  });

  it('says why auto-approve did not run a waiting plan', async () => {
    vi.mocked(policyGaps).mockResolvedValue([
      { code: 'user_data_item', message: 'The plan has user data items.' },
      { code: 'over_max_bytes', message: 'The plan is larger than the limit.' },
    ]);
    const w = await mountPage();
    expect(policyGaps).toHaveBeenCalledWith(HASH);
    const box = w.get('[data-testid="policy-gaps"]');
    expect(box.text()).toContain('did not run this plan');
    expect(box.findAll('li').map((li) => li.attributes('data-gap'))).toEqual([
      'user_data_item',
      'over_max_bytes',
    ]);
    expect(box.text()).toContain('The plan has user data items.');
  });

  it('shows no gaps note when auto-approve is off or covers the plan', async () => {
    const w = await mountPage();
    expect(w.find('[data-testid="policy-gaps"]').exists()).toBe(false);
  });

  it('still shows the plan when the gaps cannot be read', async () => {
    vi.mocked(policyGaps).mockRejectedValue(new Error('x'));
    const w = await mountPage();
    expect(w.find('[data-testid="shown-code"]').exists()).toBe(true);
    expect(w.find('[data-testid="policy-gaps"]').exists()).toBe(false);
  });

  it('shows the plan with not_undoable items first and a warning', async () => {
    const w = await mountPage();
    expect(w.get('[data-testid="short-hash"]').text()).toBe(HASH.slice(0, 12));
    expect(w.find('[data-testid="irreversible-warning"]').exists()).toBe(true);
    const rows = w.findAll('li[data-undoable]');
    expect(rows[0].attributes('data-undoable')).toBe('false');
    expect(w.get('[data-testid="shown-code"]').text()).toBe('ABCD');
    expect(cellValues(w)).toBe('');
  });

  it('wrong code clears the input and shows an inline error', async () => {
    vi.mocked(approvePlan).mockRejectedValue({ code: 'approval_denied', message: 'no' });
    vi.mocked(approvalStatus)
      .mockResolvedValueOnce({ attempts_left: 3, locked: false })
      .mockResolvedValueOnce({ attempts_left: 2, locked: false });
    const w = await mountPage();
    await typeCode(w, 'zzzz');
    expect(approvePlan).toHaveBeenCalledWith(HASH, 'ZZZZ');
    expect(w.get('[data-testid="code-error"]').text()).toContain('2');
    expect(cellValues(w)).toBe('');
    expect(w.find('[data-testid="approved"]').exists()).toBe(false);
  });

  it('locks the plan after 3 wrong attempts', async () => {
    vi.mocked(approvePlan).mockRejectedValue({ code: 'approval_denied', message: 'no' });
    vi.mocked(approvalStatus)
      .mockResolvedValueOnce({ attempts_left: 3, locked: false })
      .mockResolvedValueOnce({ attempts_left: 2, locked: false })
      .mockResolvedValueOnce({ attempts_left: 1, locked: false })
      .mockResolvedValueOnce({ attempts_left: 0, locked: true });
    const w = await mountPage();
    await typeCode(w, 'AAAA');
    await typeCode(w, 'BBBB');
    await typeCode(w, 'CCCC');
    expect(approvePlan).toHaveBeenCalledTimes(3);
    expect(w.get('[data-testid="code-input-0"]').attributes('disabled')).toBeDefined();
    expect(w.get('[data-testid="code-error"]').text()).toMatch(/lock/i);
  });

  it('starts locked after a reload when the backend says so', async () => {
    vi.mocked(approvalStatus).mockResolvedValue({ attempts_left: 0, locked: true });
    const w = await mountPage();
    expect(w.get('[data-testid="code-input-0"]').attributes('disabled')).toBeDefined();
    expect(w.find('[data-testid="locked"]').exists()).toBe(true);
  });

  it('cannot approve an expired plan', async () => {
    vi.mocked(getPlan).mockResolvedValue(plan({ status: 'expired', expires_at: Date.now() - 1000 }));
    const w = await mountPage();
    expect(w.get('[data-testid="blocked"]').text()).toMatch(/expired/i);
    expect(w.find('[data-testid="code-input-0"]').exists()).toBe(false);
  });

  it('cannot approve an already applied plan', async () => {
    vi.mocked(getPlan).mockResolvedValue(plan({ status: 'applied' }));
    const w = await mountPage();
    expect(w.get('[data-testid="blocked"]').text()).toMatch(/already been applied/i);
  });

  it('approves, then applies and shows the report', async () => {
    vi.mocked(approvePlan).mockResolvedValue({
      schema: 's',
      plan_hash: HASH,
      by: 'gui',
      at: Date.now(),
      expires_at: Date.now() + 1000,
    });
    const report: ApplyReport = {
      schema: 's',
      run_id: 'run-42',
      status: 'completed',
      freed_now: 2048,
      pending_trash: 4096,
      skipped: [],
    };
    vi.mocked(applyPlan).mockResolvedValue(report);
    const w = await mountPage();
    await typeCode(w, 'abcd');
    expect(approvePlan).toHaveBeenCalledWith(HASH, 'ABCD');
    expect(w.get('[data-testid="approved"]').text()).toContain('gui');
    expect(w.get('[data-testid="approved"]').text()).toMatch(/agent can now apply/i);

    await w.get('[data-testid="approved"] button').trigger('click');
    await flushPromises();
    expect(applyPlan).toHaveBeenCalledWith(HASH);
    const rep = w.get('[data-testid="report"]');
    expect(rep.text()).toContain('run-42');
    expect(rep.text()).toContain('2.05 KB');
    expect(rep.get('a').attributes('href')).toBe('/advanced/runs');
  });

  it('shows a plan whose approval is gone as waiting for approval, not as an error', async () => {
    vi.mocked(getPlan).mockResolvedValue(plan({ status: 'approved' }));
    vi.mocked(applyPlan).mockResolvedValue({
      schema: 'kitx9-sweep/pending@1',
      code: 'pending_approval',
      plan_hash: HASH,
      confirmation_code: 'ABCD',
      how: `kitx9-sweep approve ${HASH}`,
    });
    const w = await mountPage();
    await w.get('[data-testid="approved"] button').trigger('click');
    await flushPromises();
    const waiting = w.get('[data-testid="waiting"]');
    expect(waiting.text()).toContain('Waiting for approval');
    expect(waiting.text()).toContain('ABCD');
    expect(waiting.text()).toContain(`kitx9-sweep approve ${HASH}`);
    expect(w.text()).not.toContain('pending_approval');
    expect(w.find('[data-testid="report"]').exists()).toBe(false);
    // The code form is back, so the human can approve again.
    expect(w.find('[data-testid="code-input-0"]').exists()).toBe(true);
  });

  it('blocks paste and drop into every code input', async () => {
    const w = await mountPage();
    for (let i = 0; i < 4; i++) {
      const input = w.get(`[data-testid="code-input-${i}"]`);
      const paste = new Event('paste', { bubbles: true, cancelable: true });
      input.element.dispatchEvent(paste);
      expect(paste.defaultPrevented).toBe(true);
      const drop = new Event('drop', { bubbles: true, cancelable: true });
      input.element.dispatchEvent(drop);
      expect(drop.defaultPrevented).toBe(true);
      expect(input.attributes('autocomplete')).toBe('off');
    }
    expect(cellValues(w)).toBe('');
  });

  it('keeps one uppercase character per box and enables Approve only at four', async () => {
    const w = await mountPage();
    const submit = () => w.get('form button[type="submit"]');
    expect(submit().attributes('disabled')).toBeDefined();
    await w.get('[data-testid="code-input-0"]').setValue('a');
    await w.get('[data-testid="code-input-1"]').setValue('b');
    await w.get('[data-testid="code-input-2"]').setValue('c');
    expect(cellValues(w)).toBe('ABC');
    expect(submit().attributes('disabled')).toBeDefined();
    await w.get('[data-testid="code-input-3"]').setValue('d');
    expect(cellValues(w)).toBe('ABCD');
    expect(submit().attributes('disabled')).toBeUndefined();
    // Symbols are dropped; a second character replaces the first.
    await w.get('[data-testid="code-input-3"]').setValue('!');
    expect(cellValues(w)).toBe('ABC');
    await w.get('[data-testid="code-input-0"]').setValue('xy');
    expect(cellValues(w).charAt(0)).toBe('Y');
  });

  it('moves focus forward after a character and back on Backspace', async () => {
    const root = document.createElement('div');
    document.body.appendChild(root);
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/advanced/approve', name: 'approve', component: ApprovePage }],
    });
    await router.push({ name: 'approve', query: { hash: HASH } });
    await router.isReady();
    const w = mount(ApprovePage, { global: { plugins: [router] }, attachTo: root });
    await flushPromises();
    const cell = (i: number) => w.get(`[data-testid="code-input-${i}"]`);
    (cell(0).element as HTMLElement).focus();
    await cell(0).setValue('a');
    await flushPromises();
    expect(document.activeElement).toBe(cell(1).element);
    await cell(1).setValue('b');
    await flushPromises();
    expect(document.activeElement).toBe(cell(2).element);
    await cell(2).trigger('keydown', { key: 'Backspace' });
    await flushPromises();
    expect(document.activeElement).toBe(cell(1).element);
    expect(cellValues(w)).toBe('A');
    w.unmount();
    root.remove();
  });

  it('shows the attempts left and a danger state with the next step when locked', async () => {
    const w = await mountPage();
    expect(w.get('[data-testid="attempts-left"]').text()).toContain('3');
    vi.mocked(approvalStatus).mockResolvedValue({ attempts_left: 0, locked: true });
    const locked = await mountPage();
    expect(locked.find('[data-testid="attempts-left"]').exists()).toBe(false);
    expect(locked.get('[data-testid="locked"]').text()).toMatch(/restart|new plan/i);
  });

  it('lists pending plans when no hash is given', async () => {
    const w = await mountPage(null);
    expect(w.text()).toContain(HASH.slice(0, 12));
    vi.mocked(listPlans).mockResolvedValue([]);
    const empty = await mountPage(null);
    expect(empty.find('[data-testid="approve-empty"]').exists()).toBe(true);
  });

  it('applies an already-approved plan directly, without a code form or a new approval', async () => {
    vi.mocked(getPlan).mockResolvedValue(plan({ status: 'approved' }));
    vi.mocked(applyPlan).mockResolvedValue({
      schema: 's',
      run_id: 'run-7',
      status: 'completed',
      freed_now: 1,
      pending_trash: 0,
      skipped: [],
    });
    const w = await mountPage();
    expect(w.find('[data-testid="code-input-0"]').exists()).toBe(false);
    expect(w.find('[data-testid="blocked"]').exists()).toBe(false);
    await w.get('[data-testid="approved"] button').trigger('click');
    await flushPromises();
    expect(applyPlan).toHaveBeenCalledWith(HASH);
    expect(approvePlan).not.toHaveBeenCalled();
    expect(w.get('[data-testid="report"]').text()).toContain('run-7');
  });

  it('lists only pending plans in the picker', async () => {
    vi.mocked(listPlans).mockResolvedValue([
      plan({ plan_hash: 'a'.repeat(64), status: 'pending' }),
      plan({ plan_hash: 'b'.repeat(64), status: 'approved' }),
      plan({ plan_hash: 'c'.repeat(64), status: 'expired' }),
      plan({ plan_hash: 'd'.repeat(64), status: 'applied' }),
    ]);
    const w = await mountPage(null);
    expect(w.text()).toContain('a'.repeat(12));
    expect(w.text()).not.toContain('b'.repeat(12));
    expect(w.text()).not.toContain('c'.repeat(12));
    expect(w.text()).not.toContain('d'.repeat(12));
  });
});

describe('ApprovePage picker', () => {
  it('shows pending plans as cards and opens the chosen plan', async () => {
    vi.mocked(listPlans).mockResolvedValue([
      plan({ plan_hash: 'a'.repeat(64) }),
      plan({ plan_hash: 'b'.repeat(64) }),
    ]);
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/advanced/approve', name: 'approve', component: ApprovePage }],
    });
    await router.push({ name: 'approve' });
    await router.isReady();
    const w = mount(ApprovePage, { global: { plugins: [router] } });
    await flushPromises();
    const cards = w.findAll('[data-testid="picker-card"]');
    expect(cards).toHaveLength(2);
    expect(w.find('select').exists()).toBe(false);
    await cards[1].trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.query.hash).toBe('b'.repeat(64));
  });
});
