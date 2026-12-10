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

const row = (w: Wrapper, path: string) => w.get(`[data-testid="folder-row"][data-path="${path}"]`);
const removeButton = (w: Wrapper) => w.get('[data-testid="remove-folder"]');

/** Selects the folder's row and presses −, without waiting for the save. */
async function pressRemove(w: Wrapper, path: string) {
  await row(w, path).trigger('click');
  await removeButton(w).trigger('click');
}

async function removeFolder(w: Wrapper, path: string) {
  await pressRemove(w, path);
  await flushPromises();
}

async function press(w: Wrapper, path: string, key: string) {
  await row(w, path).trigger('keydown', { key });
  await flushPromises();
}

const selectedRows = (w: Wrapper) =>
  w.findAll('[data-testid="folder-row"][aria-selected="true"]').map((r) => r.attributes('data-path'));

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

    let finishFirst = () => {};
    vi.mocked(setSettings).mockImplementationOnce(
      (s) => new Promise((resolve) => (finishFirst = () => resolve(s))),
    );

    await pressRemove(w, '/a');
    await pressRemove(w, '/b');
    finishFirst();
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

  it('removes only the selected row, and nothing while none is selected', async () => {
    vi.mocked(getSettings).mockResolvedValue(doc({ exclusions: ['/a', '/b'] }));
    const w = await mountSection(ExclusionsSection);
    expect(selectedRows(w)).toEqual([]);
    expect(removeButton(w).attributes('disabled')).toBeDefined();

    await row(w, '/b').trigger('click');
    expect(selectedRows(w)).toEqual(['/b']);
    expect(removeButton(w).attributes('aria-label')).toBe('Remove /b');
    expect(removeButton(w).attributes('disabled')).toBeUndefined();
    expect(setSettings).not.toHaveBeenCalled();
    w.unmount();
  });

  it('selects with the arrows, removes with Delete and moves on to the next row', async () => {
    vi.mocked(getSettings).mockResolvedValue(doc({ exclusions: ['/a', '/b', '/c'] }));
    const w = await mountSection(ExclusionsSection);
    // One row is in the tab order; the arrows reach the others.
    expect(w.findAll('[data-testid="folder-row"]').map((r) => r.attributes('tabindex'))).toEqual(['0', '-1', '-1']);

    await press(w, '/a', 'ArrowDown');
    expect(selectedRows(w)).toEqual(['/b']);
    await press(w, '/b', 'Delete');
    expect(rows(w)).toEqual(['/a', '/c']);
    expect(selectedRows(w)).toEqual(['/c']);
    await press(w, '/c', 'Backspace');
    expect(selectedRows(w)).toEqual(['/a']);
    await press(w, '/a', 'Escape');
    expect(selectedRows(w)).toEqual([]);
    expect(rows(w)).toEqual(['/a']);
    w.unmount();
  });

  it('selects the folder that was just added', async () => {
    vi.mocked(getSettings).mockResolvedValue(doc({ exclusions: ['/a'] }));
    const w = await mountSection(ExclusionsSection);

    await addFolder(w, '/b');
    expect(selectedRows(w)).toEqual(['/b']);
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
    await row(w, DEV).trigger('click');
    expect(removeButton(w).attributes('disabled')).toBeDefined();
    expect(removeButton(w).attributes('title')).toBe('Add another folder before removing this one.');

    await press(w, DEV, 'Delete');
    expect(setSettings).not.toHaveBeenCalled();
    w.unmount();
  });
});
