import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Doctor } from '../api/system';

vi.mock('../api/system', () => ({ getDoctor: vi.fn() }));

import { getDoctor } from '../api/system';
import { permissionOf, useHealth } from './useHealth';

function doctor(fda: 'ok' | 'warn' | 'fail', state: 'ok' | 'fail' = 'ok'): Doctor {
  return {
    schema: 'kitx9-sweep/doctor@1',
    version: '0.1.0',
    os: 'macos',
    lang: 'en',
    lang_source: 'default',
    state_dir: '/s',
    config_dir: '/c',
    schema_version: 1,
    checks: [
      { code: 'full_disk_access', status: fda, message: '' },
      { code: 'state_dir_writable', status: state, message: '' },
    ],
  };
}

beforeEach(() => vi.mocked(getDoctor).mockReset());

describe('useHealth', () => {
  it('maps the doctor checks to ok, missing and unknown', () => {
    expect(permissionOf(doctor('ok'))).toBe('ok');
    expect(permissionOf(doctor('fail'))).toBe('missing');
    expect(permissionOf(doctor('ok', 'fail'))).toBe('missing');
    expect(permissionOf(doctor('warn'))).toBe('unknown');
  });

  it('refresh updates the dot and never throws', async () => {
    const health = useHealth();
    vi.mocked(getDoctor).mockResolvedValueOnce(doctor('fail'));
    await health.refresh();
    expect(health.permission.value).toBe('missing');

    vi.mocked(getDoctor).mockResolvedValueOnce(doctor('ok'));
    await health.refresh();
    expect(health.permission.value).toBe('ok');

    vi.mocked(getDoctor).mockRejectedValueOnce(new Error('no backend'));
    await expect(health.refresh()).resolves.toBeUndefined();
    expect(health.permission.value).toBe('unknown');
  });

  it('loadDoctor rethrows so the Doctor page can show the error', async () => {
    const health = useHealth();
    vi.mocked(getDoctor).mockRejectedValueOnce(new Error('boom'));
    await expect(health.loadDoctor()).rejects.toThrow('boom');
    expect(health.permission.value).toBe('unknown');
  });
});
