import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { PolicyProposal, PolicyStatus } from '../api/policy';

vi.mock('../api/policy', () => ({
  POLICY_ATTEMPTS_KEY: 'policy',
  getPolicy: vi.fn(),
  proposePolicy: vi.fn(),
  setPolicy: vi.fn(),
  turnOffPolicy: vi.fn(),
  policyGaps: vi.fn(),
}));
vi.mock('../api/approval', () => ({ approvalStatus: vi.fn() }));

import { approvalStatus } from '../api/approval';
import { getPolicy, proposePolicy, setPolicy, turnOffPolicy } from '../api/policy';
import SettingsPage from './SettingsPage.vue';

const GIB = 1024 ** 3;

function doc(over: Record<string, unknown> = {}) {
  return {
    schema: 'kitx9-sweep/policy@1',
    enabled: true,
    created_at: 1,
    approved_by: 'gui',
    allow_user_data: false,
    allow_native_commands: false,
    max_bytes: 20 * GIB,
    ...over,
  } as never;
}

const off: PolicyStatus = { state: 'off', message: 'Auto-approve is off: every plan waits.' };
const on: PolicyStatus = {
  state: 'on',
  message: 'Auto-approve is on.',
  policy_hash: 'a'.repeat(64),
  policy: doc(),
};

function proposal(widens: boolean): PolicyProposal {
  return { policy: doc(), current: null, widens, code: 'AB12' };
}

async function mountPage() {
  const w = mount(SettingsPage);
  await flushPromises();
  return w;
}

async function typeCode(w: Awaited<ReturnType<typeof mountPage>>, value: string) {
  for (let i = 0; i < value.length; i++) {
    await w.get(`[data-testid="code-input-${i}"]`).setValue(value[i]);
  }
  await w.get('form').trigger('submit');
  await flushPromises();
}

beforeEach(() => {
  vi.mocked(getPolicy).mockReset().mockResolvedValue(off);
  vi.mocked(proposePolicy).mockReset().mockResolvedValue(proposal(true));
  vi.mocked(setPolicy).mockReset().mockResolvedValue(on);
  vi.mocked(turnOffPolicy).mockReset().mockResolvedValue(off);
  vi.mocked(approvalStatus).mockReset().mockResolvedValue({ attempts_left: 3, locked: false });
});

describe('SettingsPage auto-approve', () => {
  it('shows the state, the options and what still asks', async () => {
    const w = await mountPage();
    expect(w.get('[data-testid="policy-state"]').text()).toBe('Off');
    expect(w.get('[data-testid="policy-switch"]').attributes('aria-checked')).toBe('false');
    expect(w.find('[data-testid="opt-user-data"]').exists()).toBe(true);
    expect(w.get('[data-part="explain"]').text()).toContain('Protected items, always.');
    expect(w.find('[data-testid="policy-code-panel"]').exists()).toBe(false);
  });

  it('turning on shows the code and stores only after the right code', async () => {
    const w = await mountPage();
    await w.get('[data-testid="policy-switch"]').trigger('click');
    await flushPromises();
    expect(proposePolicy).toHaveBeenCalledTimes(1);
    const sent = vi.mocked(proposePolicy).mock.calls[0]![0];
    expect(sent).toMatchObject({
      enabled: true,
      allow_user_data: false,
      allow_native_commands: false,
      max_bytes: 20 * GIB,
    });
    expect(sent.expires_at).toBeGreaterThan(Date.now());
    expect(setPolicy).not.toHaveBeenCalled();
    expect(w.get('[data-testid="shown-code"]').text()).toBe('AB12');
    expect(w.findAll('[data-testid^="code-input-"]')).toHaveLength(4);
    expect(w.get('[data-testid="attempts-left"]').text()).toContain('3');

    await typeCode(w, 'ab12');
    expect(setPolicy).toHaveBeenCalledWith(sent, 'AB12');
    expect(w.find('[data-testid="policy-code-panel"]').exists()).toBe(false);
    expect(w.get('[data-testid="policy-state"]').text()).toBe('On');
  });

  it('a wrong code counts an attempt and stores nothing', async () => {
    vi.mocked(setPolicy).mockRejectedValue({ code: 'approval_denied', message: 'no' });
    vi.mocked(approvalStatus)
      .mockResolvedValueOnce({ attempts_left: 3, locked: false })
      .mockResolvedValueOnce({ attempts_left: 3, locked: false })
      .mockResolvedValueOnce({ attempts_left: 2, locked: false });
    const w = await mountPage();
    await w.get('[data-testid="policy-switch"]').trigger('click');
    await flushPromises();
    await typeCode(w, 'zzzz');
    expect(w.get('[data-testid="code-error"]').text()).toContain('2');
    expect(w.get('[data-testid="policy-state"]').text()).toBe('Off');
  });

  it('shows the locked state after too many wrong codes', async () => {
    vi.mocked(approvalStatus).mockResolvedValue({ attempts_left: 0, locked: true });
    const w = await mountPage();
    await w.get('[data-testid="policy-switch"]').trigger('click');
    await flushPromises();
    expect(w.find('[data-testid="locked"]').exists()).toBe(true);
    expect((w.get('[data-testid="code-input-0"]').element as HTMLInputElement).disabled).toBe(true);
  });

  it('cancelling the code leaves auto-approve off', async () => {
    const w = await mountPage();
    await w.get('[data-testid="policy-switch"]').trigger('click');
    await flushPromises();
    await w.get('[data-testid="policy-cancel"]').trigger('click');
    expect(w.find('[data-testid="policy-code-panel"]').exists()).toBe(false);
    expect(setPolicy).not.toHaveBeenCalled();
  });

  it('turning off needs no code', async () => {
    vi.mocked(getPolicy).mockResolvedValue(on);
    const w = await mountPage();
    expect(w.get('[data-testid="policy-switch"]').attributes('aria-checked')).toBe('true');
    await w.get('[data-testid="policy-switch"]').trigger('click');
    await flushPromises();
    expect(turnOffPolicy).toHaveBeenCalledTimes(1);
    expect(proposePolicy).not.toHaveBeenCalled();
    expect(w.find('[data-testid="policy-code-panel"]').exists()).toBe(false);
    expect(w.get('[data-testid="policy-state"]').text()).toBe('Off');
  });

  it('narrowing applies at once, widening asks for the code', async () => {
    vi.mocked(getPolicy).mockResolvedValue(on);
    vi.mocked(proposePolicy).mockResolvedValueOnce(proposal(false));
    const w = await mountPage();
    await w.get('[data-testid="opt-max"]').setValue(String(GIB));
    await flushPromises();
    expect(setPolicy).toHaveBeenCalledWith(expect.objectContaining({ max_bytes: GIB }), '');
    expect(w.find('[data-testid="policy-code-panel"]').exists()).toBe(false);

    vi.mocked(setPolicy).mockClear();
    vi.mocked(proposePolicy).mockResolvedValueOnce(proposal(true));
    await w.get('[data-testid="opt-user-data"]').setValue(true);
    await flushPromises();
    expect(setPolicy).not.toHaveBeenCalled();
    expect(w.find('[data-testid="policy-code-panel"]').exists()).toBe(true);
  });

  it('shows a failure to change instead of pretending', async () => {
    vi.mocked(proposePolicy).mockRejectedValue({ code: 'invalid_policy', message: 'bad expiry' });
    const w = await mountPage();
    await w.get('[data-testid="policy-switch"]').trigger('click');
    await flushPromises();
    expect(w.get('[data-testid="policy-error"]').text()).toContain('bad expiry');
  });
});
