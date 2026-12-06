import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { Doctor, Overview } from '../api/system';

vi.mock('../api/system', () => ({ getOverview: vi.fn(), getDoctor: vi.fn() }));
vi.mock('../api/policy', () => ({ getPolicy: vi.fn() }));

import { getPolicy } from '../api/policy';
import { getDoctor, getOverview } from '../api/system';
import HomePage from './HomePage.vue';

const GIB = 1024 ** 3;

function fixture(patch: Partial<Overview> = {}): Overview {
  return {
    schema: 'kitx9-sweep/overview@1',
    home_volume: { total_bytes: 500 * GIB, free_bytes: 100 * GIB },
    latest_scan: {
      created_at: Date.now() - 2 * 3_600_000,
      totals: { bytes_logical: 20 * GIB, bytes_reclaimable: 12 * GIB, estimate: true, items: 42 },
    },
    plans_waiting_for_approval: 2,
    pending_trash_bytes: 3 * GIB,
    permission: 'ok',
    runs_skipped: 0,
    recent_runs: [
      {
        id: 'run-1',
        started_at: 1_796_518_800_000,
        finished_at: 1_796_518_805_000,
        plan_hash: 'a'.repeat(64),
        approved_by: 'gui',
        items: 5,
        freed: 0,
        pending_trash: 2 * GIB,
        status: 'completed',
        undone: false,
      },
    ],
    ...patch,
  };
}

const doctorFixture: Doctor = {
  schema: 'kitx9-sweep/doctor@1',
  version: '0.1.0',
  os: 'macos',
  lang: 'en',
  lang_source: 'default',
  state_dir: '/s',
  config_dir: '/c',
  schema_version: 1,
  checks: [
    { code: 'state_dir_writable', status: 'ok', message: 'State directory is writable.' },
    {
      code: 'full_disk_access',
      status: 'fail',
      message: 'Full Disk Access is not granted.',
      remediation: 'Open System Settings > Privacy & Security > Full Disk Access.',
    },
  ],
} as Doctor;

async function mountPage() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/:p(.*)*', component: { template: '<div />' } }],
  });
  const wrapper = mount(HomePage, { global: { plugins: [router] } });
  await flushPromises();
  return wrapper;
}

describe('HomePage', () => {
  beforeEach(() => {
    vi.mocked(getOverview).mockReset();
    vi.mocked(getDoctor).mockReset();
    vi.mocked(getDoctor).mockResolvedValue(doctorFixture);
    vi.mocked(getPolicy).mockReset().mockResolvedValue({ state: 'off', message: 'off' });
  });

  it('shows whether auto-approve is on and links to Settings', async () => {
    vi.mocked(getOverview).mockResolvedValue(fixture());
    vi.mocked(getPolicy).mockResolvedValue({ state: 'on', message: 'on' });
    const w = await mountPage();
    const tile = w.get('[data-tile="auto-approve"]');
    expect(tile.get('[data-part="value"]').text()).toBe('On');
    expect(tile.get('a').attributes('href')).toBe('/settings');
  });

  it('shows Off, and leaves the tile out when the policy cannot be read', async () => {
    vi.mocked(getOverview).mockResolvedValue(fixture());
    let w = await mountPage();
    expect(w.get('[data-tile="auto-approve"] [data-part="value"]').text()).toBe('Off');
    vi.mocked(getPolicy).mockRejectedValue(new Error('x'));
    w = await mountPage();
    expect(w.find('[data-tile="auto-approve"]').exists()).toBe(false);
    expect(w.find('[data-tile="waiting"]').exists()).toBe(true);
  });

  it('renders the overview', async () => {
    vi.mocked(getOverview).mockResolvedValue(fixture());
    const w = await mountPage();
    expect(w.get('[data-part="headline"]').text()).toBe('~12.0 GiB');
    expect(w.get('[data-part="headline-sub"]').text()).toContain('100.0 GiB free on this disk');
    expect(w.get('[data-tile="waiting"]').attributes('data-tone')).toBe('pending');
    expect(w.get('[data-tile="waiting"]').text()).toContain('Go to Approve');
    expect(w.get('[data-tile="trash"] [data-part="value"]').text()).toBe('3.0 GiB');
    expect(w.get('[data-tile="scan"] [data-part="value"]').text()).toBe('2 h ago');
    const keys = w.findAll('[data-key]').map((e) => e.attributes('data-key'));
    expect(keys).toEqual(['other', 'reclaimable', 'pending', 'free']);
    expect(w.findAll('[data-part="run"]')).toHaveLength(1);
    expect(w.get('[data-part="run-pending"]').text()).toContain('2.0 GiB pending in trash');
  });

  it('shows the fix for a missing permission in words', async () => {
    vi.mocked(getOverview).mockResolvedValue(fixture());
    const w = await mountPage();
    const row = w.get('[data-check="full_disk_access"]');
    expect(row.attributes('data-status')).toBe('fail');
    expect(row.get('[data-part="remediation"]').text()).toContain('System Settings');
    expect(w.get('[data-check="state_dir_writable"]').find('[data-part="remediation"]').exists()).toBe(false);
  });

  it('handles no scan yet', async () => {
    vi.mocked(getOverview).mockResolvedValue(fixture({ latest_scan: null, recent_runs: [] }));
    const w = await mountPage();
    expect(w.find('[data-part="headline"]').exists()).toBe(false);
    expect(w.get('[data-part="no-scan"]').text()).toContain('No scan yet');
    const keys = w.findAll('[data-key]').map((e) => e.attributes('data-key'));
    expect(keys).not.toContain('reclaimable');
    expect(w.get('[data-tile="scan"] [data-part="value"]').text()).toBe('Never');
    expect(w.text()).toContain('No runs yet');
  });

  it('handles zero plans waiting', async () => {
    vi.mocked(getOverview).mockResolvedValue(fixture({ plans_waiting_for_approval: 0 }));
    const w = await mountPage();
    const tile = w.get('[data-tile="waiting"]');
    expect(tile.attributes('data-tone')).toBe('default');
    expect(tile.text()).toContain('No plans are waiting.');
    expect(tile.find('a').exists()).toBe(false);
  });

  it('shows an error with retry', async () => {
    vi.mocked(getOverview).mockRejectedValueOnce(new Error('boom'));
    const w = await mountPage();
    expect(w.find('[role="alert"]').exists()).toBe(true);
    vi.mocked(getOverview).mockResolvedValue(fixture());
    await w.get('[role="alert"] button').trigger('click');
    await flushPromises();
    expect(w.find('[role="alert"]').exists()).toBe(false);
    expect(w.find('[data-part="headline"]').exists()).toBe(true);
  });
});
