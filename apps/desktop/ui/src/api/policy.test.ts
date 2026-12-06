import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { getPolicy, policyGaps, proposePolicy, setPolicy, turnOffPolicy } from './policy';

const settings = {
  enabled: true,
  allow_user_data: false,
  allow_native_commands: false,
  max_bytes: null,
  expires_at: null,
};

beforeEach(() => vi.mocked(invoke).mockReset());

it('invokes the policy commands with their arguments', async () => {
  vi.mocked(invoke).mockResolvedValue({});
  await getPolicy();
  await proposePolicy(settings);
  await setPolicy(settings, 'ABCD');
  await turnOffPolicy();
  await policyGaps('h');
  expect(vi.mocked(invoke).mock.calls).toEqual([
    ['get_policy'],
    ['propose_policy', { settings }],
    ['set_policy', { settings, code: 'ABCD' }],
    ['turn_off_policy'],
    ['policy_gaps', { hash: 'h' }],
  ]);
});
