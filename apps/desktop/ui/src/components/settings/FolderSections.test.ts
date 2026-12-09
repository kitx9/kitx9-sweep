import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { defineComponent, h, onMounted, type Component } from 'vue';

vi.mock('../../api/settings', () => ({
  getSettings: vi.fn(),
  setSettings: vi.fn(),
  detectedProjectFolders: vi.fn(),
}));
vi.mock('../../api/dialog', () => ({ pickFolder: vi.fn() }));

import { pickFolder } from '../../api/dialog';
import { detectedProjectFolders, getSettings, setSettings, type UserSettings } from '../../api/settings';
import { useUserSettings } from '../../composables/useUserSettings';
import { homeDir } from '../../format';
import ExclusionsSection from './ExclusionsSection.vue';
import ProjectFoldersSection from './ProjectFoldersSection.vue';

const SCHEMA = 'kitx9-sweep/settings@1';
const DEV = '/Users/me/Developer';
const PROJECTS = '/Users/me/Projects';
const MINE = '/Users/me/code';

function doc(over: Partial<UserSettings> = {}): UserSettings {
  return { schema: SCHEMA, project_roots: [], exclusions: [], ...over };
}

/** Mounts one section on a real settings store, as the Settings page does. */
async function mountSection(section: Component) {
  const Host = defineComponent({
    setup() {
      const store = useUserSettings();
      onMounted(store.load);
      return () => (store.settings ? h(section, { store }) : null);
    },
  });
  const w = mount(Host);
  await flushPromises();
  return w;
}

type Wrapper = Awaited<ReturnType<typeof mountSection>>;

const rows = (w: Wrapper) => w.findAll('[data-testid="folder-row"]').map((r) => r.text());

async function addFolder(w: Wrapper, path: string | null) {
  vi.mocked(pickFolder).mockResolvedValueOnce(path);
  await w.get('[data-testid="add-folder"]').trigger('click');
  await flushPromises();
}

async function removeFolder(w: Wrapper, label: string) {
  await w.get(`[aria-label="Remove ${label}"]`).trigger('click');
  await flushPromises();
}

beforeEach(() => {
  homeDir.value = '/Users/me';
  vi.mocked(getSettings).mockReset().mockResolvedValue(doc());
  vi.mocked(setSettings).mockReset().mockImplementation(async (s) => s);
  vi.mocked(detectedProjectFolders).mockReset().mockResolvedValue([DEV, PROJECTS]);
  vi.mocked(pickFolder).mockReset();
});

describe('ExclusionsSection', () => {
  it('adds a picked folder and saves it', async () => {
    const w = await mountSection(ExclusionsSection);
    expect(w.get('[data-testid="folder-empty"]').text()).toContain('No exclusions');

    await addFolder(w, '/Users/me/Movies');
    expect(setSettings).toHaveBeenCalledExactlyOnceWith(doc({ exclusions: ['/Users/me/Movies'] }));
    expect(rows(w)).toEqual(['~/Movies']);
    w.unmount();
  });

  it('removes a folder and saves the rest, keeping the project folders', async () => {
    vi.mocked(getSettings).mockResolvedValue(doc({ project_roots: [MINE], exclusions: ['/a', '/b'] }));
    const w = await mountSection(ExclusionsSection);

    await removeFolder(w, '/a');
    expect(setSettings).toHaveBeenCalledExactlyOnceWith(doc({ project_roots: [MINE], exclusions: ['/b'] }));
    expect(rows(w)).toEqual(['/b']);
    w.unmount();
  });

  it('does not lose a removal when another follows before it is saved', async () => {
    vi.mocked(getSettings).mockResolvedValue(doc({ exclusions: ['/a', '/b', '/c'] }));
    const w = await mountSection(ExclusionsSection);

    void w.get('[aria-label="Remove /a"]').trigger('click');
    void w.get('[aria-label="Remove /b"]').trigger('click');
    await flushPromises();
    expect(vi.mocked(setSettings).mock.lastCall![0].exclusions).toEqual(['/c']);
    w.unmount();
  });

  it('saves nothing when the picker is cancelled or the folder is already listed', async () => {
    vi.mocked(getSettings).mockResolvedValue(doc({ exclusions: ['/a'] }));
    const w = await mountSection(ExclusionsSection);

    await addFolder(w, null);
    await addFolder(w, '/a');
    expect(setSettings).not.toHaveBeenCalled();
    w.unmount();
  });

  it('keeps the stored list when saving fails', async () => {
    vi.mocked(setSettings).mockRejectedValue({ code: 'io', message: 'disk full' });
    const w = await mountSection(ExclusionsSection);

    await addFolder(w, '/a');
    expect(rows(w)).toEqual([]);
    w.unmount();
  });

  it('says so when the folder picker cannot open', async () => {
    const w = await mountSection(ExclusionsSection);
    vi.mocked(pickFolder).mockRejectedValueOnce(new Error('no picker'));
    await w.get('[data-testid="add-folder"]').trigger('click');
    await flushPromises();
    expect(w.get('[role="alert"]').text()).toBe('no picker');
    expect(setSettings).not.toHaveBeenCalled();
    w.unmount();
  });
});

describe('ProjectFoldersSection', () => {
  it('shows the detected folders as auto-detected while none are saved', async () => {
    const w = await mountSection(ProjectFoldersSection);
    expect(rows(w)).toEqual(['~/DeveloperAuto-detected', '~/ProjectsAuto-detected']);
    expect(w.find('[data-testid="reset-folders"]').exists()).toBe(false);
    expect(setSettings).not.toHaveBeenCalled();
    w.unmount();
  });

  it('copies the detected folders into the saved list on the first add', async () => {
    const w = await mountSection(ProjectFoldersSection);

    await addFolder(w, MINE);
    expect(setSettings).toHaveBeenCalledExactlyOnceWith(doc({ project_roots: [DEV, PROJECTS, MINE] }));
    expect(rows(w)).toEqual(['~/DeveloperAuto-detected', '~/ProjectsAuto-detected', '~/codeAdded by you']);
    expect(w.find('[data-testid="reset-folders"]').exists()).toBe(true);
    w.unmount();
  });

  it('saves the remaining detected folders on the first removal', async () => {
    const w = await mountSection(ProjectFoldersSection);

    await removeFolder(w, DEV);
    expect(setSettings).toHaveBeenCalledExactlyOnceWith(doc({ project_roots: [PROJECTS] }));
    expect(rows(w)).toEqual(['~/ProjectsAuto-detected']);
    w.unmount();
  });

  it('clears the saved list on reset', async () => {
    vi.mocked(getSettings).mockResolvedValue(doc({ project_roots: [MINE], exclusions: ['/a'] }));
    const w = await mountSection(ProjectFoldersSection);
    expect(rows(w)).toEqual(['~/codeAdded by you']);

    await w.get('[data-testid="reset-folders"]').trigger('click');
    await flushPromises();
    expect(setSettings).toHaveBeenCalledExactlyOnceWith(doc({ exclusions: ['/a'] }));
    expect(rows(w)).toHaveLength(2);
    w.unmount();
  });

  it('refuses the home folder and any folder that contains it', async () => {
    const w = await mountSection(ProjectFoldersSection);
    for (const path of ['/Users/me', '/Users/me/', '/Users', '/']) {
      await addFolder(w, path);
      expect(w.find('[data-testid="home-refused"]').exists(), path).toBe(true);
    }
    expect(setSettings).not.toHaveBeenCalled();

    await addFolder(w, '/Users/meg');
    expect(w.find('[data-testid="home-refused"]').exists()).toBe(false);
    expect(setSettings).toHaveBeenCalledOnce();
    w.unmount();
  });

  it('does not offer to remove the only auto-detected folder, which would come straight back', async () => {
    vi.mocked(detectedProjectFolders).mockResolvedValue([DEV]);
    const w = await mountSection(ProjectFoldersSection);
    expect(w.get('[data-testid="remove-folder"]').attributes('disabled')).toBeDefined();
    w.unmount();
  });
});
