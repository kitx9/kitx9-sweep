import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import { getDoctor, getOverview, type Doctor, type Overview } from './system';

beforeEach(() => vi.mocked(invoke).mockReset());

it('getDoctor invokes doctor', async () => {
  const doctor: Doctor = {
    schema: 'kitx9-sweep/doctor@1',
    version: '0.1.0',
    os: 'macos',
    lang: 'en',
    lang_source: 'default',
    state_dir: '/state',
    config_dir: '/config',
    schema_version: 1,
    checks: [],
  };
  vi.mocked(invoke).mockResolvedValue(doctor);
  expect(await getDoctor()).toEqual(doctor);
  expect(invoke).toHaveBeenCalledWith('doctor');
});

it('getOverview invokes overview', async () => {
  const overview: Overview = {
    schema: 'kitx9-sweep/overview@1',
    plans_waiting_for_approval: 2,
    pending_trash_bytes: 4096,
    runs_skipped: 0,
    recent_runs: [],
    permission: 'ok',
  };
  vi.mocked(invoke).mockResolvedValue(overview);
  expect(await getOverview()).toEqual(overview);
  expect(invoke).toHaveBeenCalledWith('overview');
});
