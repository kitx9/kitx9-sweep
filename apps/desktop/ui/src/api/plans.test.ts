import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { applyPlan, approvePlan, createPlan, getPlan, listPlans } from './plans';

beforeEach(() => vi.mocked(invoke).mockReset());

it('createPlan invokes create_plan with itemIds', async () => {
  vi.mocked(invoke).mockResolvedValue({ plan_hash: 'abc' });
  await createPlan(['id-1', 'id-2']);
  expect(invoke).toHaveBeenCalledWith('create_plan', { itemIds: ['id-1', 'id-2'] });
});

it('listPlans invokes list_plans', async () => {
  vi.mocked(invoke).mockResolvedValue([]);
  expect(await listPlans()).toEqual([]);
  expect(invoke).toHaveBeenCalledWith('list_plans');
});

it('getPlan invokes get_plan with hash', async () => {
  vi.mocked(invoke).mockResolvedValue({ plan_hash: 'abc' });
  await getPlan('abc');
  expect(invoke).toHaveBeenCalledWith('get_plan', { hash: 'abc' });
});

it('approvePlan invokes approve with hash and code', async () => {
  vi.mocked(invoke).mockResolvedValue({ plan_hash: 'abc', by: 'gui' });
  await approvePlan('abc', 'ABCD');
  expect(invoke).toHaveBeenCalledWith('approve', { hash: 'abc', code: 'ABCD' });
});

it('applyPlan invokes apply with hash', async () => {
  vi.mocked(invoke).mockResolvedValue({ run_id: 'run-1' });
  await applyPlan('abc');
  expect(invoke).toHaveBeenCalledWith('apply', { hash: 'abc' });
});
