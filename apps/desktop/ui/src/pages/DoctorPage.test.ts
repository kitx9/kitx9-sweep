import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Doctor } from '../api/system';

vi.mock('../api/system', () => ({ getDoctor: vi.fn() }));

import { getDoctor } from '../api/system';
import DoctorPage from './DoctorPage.vue';

const sample: Doctor = {
  schema: 'kitx9-sweep/doctor@1',
  version: '0.1.0',
  os: 'macos',
  lang: 'en',
  lang_source: 'config',
  state_dir: '/Users/u/Library/Application Support/kitx9-sweep',
  config_dir: '/Users/u/Library/Preferences/kitx9-sweep',
  schema_version: 1,
  checks: [
    { code: 'full_disk_access', status: 'fail', message: 'Full Disk Access is not granted.', remediation: 'Open System Settings > Full Disk Access.' },
    { code: 'state_dir_writable', status: 'ok', message: 'State directory is writable.', remediation: null },
    { code: 'local_snapshots', status: 'warn', message: '2 snapshots present.', remediation: 'Thin them with tmutil.' },
  ],
};

beforeEach(() => {
  vi.mocked(getDoctor).mockReset();
});

describe('DoctorPage', () => {
  it('renders one card per check with fix steps only for checks that need them', async () => {
    vi.mocked(getDoctor).mockResolvedValue(sample);
    const wrapper = mount(DoctorPage);
    await flushPromises();

    const cards = wrapper.findAll('[data-testid="doctor-check"]');
    expect(cards).toHaveLength(3);
    expect(cards[0]!.text()).toContain('Full Disk Access');
    expect(cards[0]!.text()).toContain('Full Disk Access is not granted.');
    expect(cards[0]!.find('[data-testid="doctor-remediation"]').text()).toContain('Open System Settings');
    expect(cards[1]!.find('[data-testid="doctor-remediation"]').exists()).toBe(false);
    expect(cards[2]!.attributes('data-status')).toBe('warn');
    expect(wrapper.find('[data-testid="doctor-summary"]').text()).toContain('2 check(s) need attention');
  });

  it('shows version, OS, language with its source and copyable directories', async () => {
    vi.mocked(getDoctor).mockResolvedValue(sample);
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.assign(navigator, { clipboard: { writeText } });
    const wrapper = mount(DoctorPage);
    await flushPromises();

    const env = wrapper.find('[data-testid="doctor-env"]').text();
    expect(env).toContain('0.1.0');
    expect(env).toContain('macOS');
    expect(env).toContain('Config file');
    expect(wrapper.text()).toContain(sample.state_dir);
    expect(wrapper.text()).toContain(sample.config_dir);

    await wrapper.findAll('button').find((b) => b.text() === 'Copy')!.trigger('click');
    await flushPromises();
    expect(writeText).toHaveBeenCalledWith(sample.state_dir);
    expect(wrapper.text()).toContain('Copied');
  });

  it('says so when every check passes', async () => {
    vi.mocked(getDoctor).mockResolvedValue({ ...sample, checks: [sample.checks[1]!] });
    const wrapper = mount(DoctorPage);
    await flushPromises();
    expect(wrapper.find('[data-testid="doctor-summary"]').text()).toBe('All checks passed');
  });

  it('shows an error with retry', async () => {
    vi.mocked(getDoctor).mockRejectedValueOnce({ schema: 'kitx9-sweep/error@4', code: 'internal', exit_code: 1, message: 'boom' });
    const wrapper = mount(DoctorPage);
    await flushPromises();
    expect(wrapper.text()).toContain('Failed to run checks');
    vi.mocked(getDoctor).mockResolvedValueOnce(sample);
    await wrapper.findAll('button').find((b) => b.text() === 'Try again')!.trigger('click');
    await flushPromises();
    expect(wrapper.findAll('[data-testid="doctor-check"]')).toHaveLength(3);
  });
});
