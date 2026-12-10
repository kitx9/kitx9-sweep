import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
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
vi.mock('../api/settings', () => ({
  getSettings: vi.fn(),
  setSettings: vi.fn(),
  detectedProjectFolders: vi.fn(),
}));
vi.mock('../api/dialog', () => ({ pickFolder: vi.fn() }));
vi.mock('../api/system', () => ({ getFullDiskAccess: vi.fn(), openFullDiskAccessSettings: vi.fn() }));

import { approvalStatus } from '../api/approval';
import { pickFolder } from '../api/dialog';
import { getPolicy, proposePolicy, setPolicy, turnOffPolicy } from '../api/policy';
import { detectedProjectFolders, getSettings, setSettings } from '../api/settings';
import { getFullDiskAccess, openFullDiskAccessSettings } from '../api/system';
import { useFullDiskAccessPrompt } from '../composables/useFullDiskAccessPrompt';
import { THEME_STORAGE_KEY } from '../composables/useTheme';
import { currentLang } from '../i18n';
import SettingsPage from './SettingsPage.vue';

const GIB = 1024 ** 3;

/** The developer pages that Advanced links to: route name and path. */
const ADVANCED: [name: string, path: string][] = [
  ['scan', '/advanced/scan'],
  ['plan', '/advanced/plan'],
  ['approve', '/advanced/approve'],
  ['runs', '/advanced/runs'],
  ['doctor', '/advanced/doctor'],
];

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

/** Mounts Settings as it opens for everyone: Developer tools closed. */
async function mountPage() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/settings', component: { template: '<div />' } },
      ...ADVANCED.map(([name, path]) => ({ path, name, component: { template: '<div />' } })),
    ],
  });
  const w = mount(SettingsPage, { global: { plugins: [router] } });
  await flushPromises();
  return w;
}

async function openAdvanced(w: Awaited<ReturnType<typeof mountPage>>) {
  await w.get('[data-testid="advanced-toggle"]').trigger('click');
  await flushPromises();
}

/** Mounts Settings with Developer tools open, where the auto-approve settings are. */
async function mountOpenedPage() {
  const w = await mountPage();
  await openAdvanced(w);
  return w;
}

async function typeCode(w: Awaited<ReturnType<typeof mountPage>>, value: string) {
  for (let i = 0; i < value.length; i++) {
    await w.get(`[data-testid="code-input-${i}"]`).setValue(value[i]);
  }
  await w.get('form').trigger('submit');
  await flushPromises();
}

/**
 * How `v-show` shows an element: `''` when shown, `'none'` when hidden. It is
 * read from the inline style, which jsdom's computed style does not reflect.
 */
function inlineDisplay(w: Awaited<ReturnType<typeof mountPage>>, selector: string): string {
  // The wrapper always holds a DOM element here.
  const element = w.get(selector).element as HTMLElement;
  return element.style.display;
}

beforeEach(() => {
  vi.mocked(getPolicy).mockReset().mockResolvedValue(off);
  vi.mocked(proposePolicy).mockReset().mockResolvedValue(proposal(true));
  vi.mocked(setPolicy).mockReset().mockResolvedValue(on);
  vi.mocked(turnOffPolicy).mockReset().mockResolvedValue(off);
  vi.mocked(approvalStatus).mockReset().mockResolvedValue({ attempts_left: 3, locked: false });
  vi.mocked(getSettings).mockReset().mockResolvedValue({ schema: 'kitx9-sweep/settings@1' });
  vi.mocked(setSettings).mockReset().mockImplementation(async (s) => s);
  vi.mocked(detectedProjectFolders).mockReset().mockResolvedValue([]);
  vi.mocked(pickFolder).mockReset();
  vi.mocked(getFullDiskAccess).mockReset().mockResolvedValue('not_applicable');
  vi.mocked(openFullDiskAccessSettings).mockReset().mockResolvedValue(undefined);
  useFullDiskAccessPrompt().finish();
});

describe('SettingsPage folders', () => {
  it('shows General, Project folders and Exclusions, open, above Developer tools', async () => {
    const w = await mountPage();
    const order = w.findAll('[data-section]').map((s) => s.attributes('data-section'));
    expect(order).toEqual(['general', 'project-folders', 'exclusions', 'advanced']);
    expect(w.findAll('[data-testid="add-folder"]')).toHaveLength(2);
    w.unmount();
  });

  it('switches the theme and the language from General', async () => {
    const w = await mountPage();
    const general = w.get('[data-section="general"]');
    await general.get('[data-row="appearance"] [role="radio"][data-value="dark"]').trigger('click');
    expect(document.documentElement.dataset.theme).toBe('dark');
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBe('dark');
    const language = general.get('[data-row="language"] select');
    // Each language is listed under its own name.
    expect(language.findAll('option').map((o) => o.attributes('value'))).toEqual(['en', 'vi']);
    expect(language.findAll('option')[0]!.text()).toBe('English');
    await language.setValue('vi');
    await flushPromises();
    expect(currentLang.value).toBe('vi');
    currentLang.value = 'en';
    window.localStorage.removeItem(THEME_STORAGE_KEY);
    w.unmount();
  });

  it('has no Full Disk Access row where there is no such permission', async () => {
    const w = await mountPage();
    expect(w.find('[data-row="full-disk-access"]').exists()).toBe(false);
    w.unmount();
  });

  it('shows Full Disk Access off, and opens the sheet that explains it', async () => {
    vi.mocked(getFullDiskAccess).mockResolvedValue('denied');
    const w = await mountPage();
    expect(w.get('[data-testid="fda-state"]').text()).toBe('Off');

    await w.get('[data-testid="fda-open"]').trigger('click');
    expect(useFullDiskAccessPrompt().visible.value).toBe(true);
    expect(openFullDiskAccessSettings).not.toHaveBeenCalled();

    // Back from System Settings with access on.
    vi.mocked(getFullDiskAccess).mockResolvedValue('granted');
    window.dispatchEvent(new Event('focus'));
    await flushPromises();
    expect(w.get('[data-testid="fda-state"]').text()).toBe('On');
    w.unmount();
  });

  it('goes straight to System Settings once Full Disk Access is on', async () => {
    vi.mocked(getFullDiskAccess).mockResolvedValue('granted');
    const w = await mountPage();
    await w.get('[data-testid="fda-open"]').trigger('click');
    await flushPromises();
    expect(openFullDiskAccessSettings).toHaveBeenCalledOnce();
    expect(useFullDiskAccessPrompt().visible.value).toBe(false);
    w.unmount();
  });

  it('confirms a save, and reports one that fails', async () => {
    const w = await mountPage();
    const addExclusion = async (path: string) => {
      vi.mocked(pickFolder).mockResolvedValueOnce(path);
      await w.get('[data-section="exclusions"] [data-testid="add-folder"]').trigger('click');
      await flushPromises();
    };
    expect(w.find('[data-testid="saved"]').exists()).toBe(false);

    await addExclusion('/a');
    expect(w.get('[data-testid="saved"]').text()).toBe('Saved');

    vi.mocked(setSettings).mockRejectedValueOnce({ code: 'io', message: 'disk full' });
    await addExclusion('/b');
    expect(w.get('[data-testid="save-error"]').text()).toContain('disk full');
    expect(w.find('[data-testid="saved"]').exists()).toBe(false);
    w.unmount();
  });

  it('offers a retry when the settings cannot be loaded', async () => {
    vi.mocked(getSettings).mockRejectedValueOnce({ code: 'io', message: 'unreadable' });
    const w = await mountPage();
    expect(w.get('[role="alert"]').text()).toContain('unreadable');

    await w.get('[role="alert"] button').trigger('click');
    await flushPromises();
    expect(w.find('[data-section="exclusions"]').exists()).toBe(true);
    w.unmount();
  });
});

describe('SettingsPage Developer tools', () => {
  it('has no plan, approval or policy wording outside Developer tools', async () => {
    const w = await mountPage();
    const outside = w.element.cloneNode(true) as HTMLElement;
    outside.querySelector('[data-testid="advanced-body"]')!.remove();
    expect(outside.textContent).not.toMatch(/plan|approv|polic|code|auto-/i);
    // The entry is one collapsed disclosure at the bottom, explained as for agents.
    const sections = w.findAll('[data-page="settings"] section');
    expect(sections.at(-1)!.attributes('data-section')).toBe('advanced');
    expect(w.get('[data-testid="advanced-toggle"]').text()).toContain('Developer tools');
    expect(w.get('[data-testid="advanced-hint"]').text()).toContain('AI agents and the command line');
    w.unmount();
  });

  it('is closed until opened, and nothing of auto-approve loads before that', async () => {
    const w = await mountPage();
    const toggle = w.get('[data-testid="advanced-toggle"]');
    expect(toggle.attributes('aria-expanded')).toBe('false');
    expect(toggle.attributes('aria-describedby')).toBe(w.get('[data-testid="advanced-hint"]').attributes('id'));
    expect(w.find('[data-testid="policy-state"]').exists()).toBe(false);
    expect(getPolicy).not.toHaveBeenCalled();

    await openAdvanced(w);
    expect(toggle.attributes('aria-expanded')).toBe('true');
    expect(inlineDisplay(w, '[data-testid="advanced-body"]')).toBe('');
    expect(w.get('[data-testid="policy-state"]').text()).toBe('Off');
    w.unmount();
  });

  it('links to the five developer pages', async () => {
    const w = await mountOpenedPage();
    const links = w
      .findAll('[data-testid="advanced-body"] a')
      .map((a) => [a.attributes('data-advanced'), a.attributes('href')]);
    expect(links).toEqual(ADVANCED);
    expect(w.get('[data-advanced="doctor"]').text()).toBe('Doctor');
    w.unmount();
  });

  it('collapses and reopens without losing a change in progress', async () => {
    const w = await mountOpenedPage();
    await w.get('[data-testid="policy-switch"]').trigger('click');
    await flushPromises();
    expect(w.find('[data-testid="policy-code-panel"]').exists()).toBe(true);

    await w.get('[data-testid="advanced-toggle"]').trigger('click');
    await flushPromises();
    expect(w.get('[data-testid="advanced-toggle"]').attributes('aria-expanded')).toBe('false');
    // The box fades out before it is hidden.
    await vi.waitFor(() => {
      expect(inlineDisplay(w, '[data-testid="advanced-body"]')).toBe('none');
    });

    await openAdvanced(w);
    // The code that was asked for is still there: nothing was sent or lost.
    expect(w.find('[data-testid="policy-code-panel"]').exists()).toBe(true);
    expect(proposePolicy).toHaveBeenCalledTimes(1);
    expect(setPolicy).not.toHaveBeenCalled();
    w.unmount();
  });
});

describe('SettingsPage auto-approve', () => {
  it('shows the state, the options and what still asks', async () => {
    const w = await mountOpenedPage();
    expect(w.get('[data-testid="policy-state"]').text()).toBe('Off');
    expect(w.get('[data-testid="policy-switch"]').attributes('aria-checked')).toBe('false');
    expect(w.find('[data-testid="opt-user-data"]').exists()).toBe(true);
    expect(w.get('[data-part="explain"]').text()).toContain('Protected items, always.');
    expect(w.find('[data-testid="policy-code-panel"]').exists()).toBe(false);
  });

  it('turning on shows the code and stores only after the right code', async () => {
    const w = await mountOpenedPage();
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
    const w = await mountOpenedPage();
    await w.get('[data-testid="policy-switch"]').trigger('click');
    await flushPromises();
    await typeCode(w, 'zzzz');
    expect(w.get('[data-testid="code-error"]').text()).toContain('2');
    expect(w.get('[data-testid="policy-state"]').text()).toBe('Off');
  });

  it('shows the locked state after too many wrong codes', async () => {
    vi.mocked(approvalStatus).mockResolvedValue({ attempts_left: 0, locked: true });
    const w = await mountOpenedPage();
    await w.get('[data-testid="policy-switch"]').trigger('click');
    await flushPromises();
    expect(w.find('[data-testid="locked"]').exists()).toBe(true);
    expect((w.get('[data-testid="code-input-0"]').element as HTMLInputElement).disabled).toBe(true);
  });

  it('cancelling the code leaves auto-approve off', async () => {
    const w = await mountOpenedPage();
    await w.get('[data-testid="policy-switch"]').trigger('click');
    await flushPromises();
    await w.get('[data-testid="policy-cancel"]').trigger('click');
    expect(w.find('[data-testid="policy-code-panel"]').exists()).toBe(false);
    expect(setPolicy).not.toHaveBeenCalled();
  });

  it('turning off needs no code', async () => {
    vi.mocked(getPolicy).mockResolvedValue(on);
    const w = await mountOpenedPage();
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
    const w = await mountOpenedPage();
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
    const w = await mountOpenedPage();
    await w.get('[data-testid="policy-switch"]').trigger('click');
    await flushPromises();
    expect(w.get('[data-testid="policy-error"]').text()).toContain('bad expiry');
  });
});
