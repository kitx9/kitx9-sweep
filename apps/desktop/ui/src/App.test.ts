import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { defineComponent, h } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';

type ListenerCallback = (event: { payload: { route: string; hash?: string } }) => void;

const unlisten = vi.fn();
let capturedCallback: ListenerCallback | null = null;

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (_event: string, cb: ListenerCallback) => {
    capturedCallback = cb;
    return unlisten;
  }),
}));

vi.mock('./api/app', () => ({
  getLanguage: vi.fn(async () => 'en'),
  setLanguage: vi.fn(async (lang: string) => lang),
  getHomeDir: vi.fn(async () => null),
}));

import { listen } from '@tauri-apps/api/event';
import { routes } from './router';
import App from './App.vue';
import ToolbarActions from './components/shell/ToolbarActions.vue';
import PageHeader from './components/ui/PageHeader.vue';
import { setLanguage as setBackendLanguage } from './api/app';
import { useToolbarText } from './composables/useToolbar';
import { currentLang, setLanguage } from './i18n';

let pageMounts = 0;

function makeRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: routes.map((r) => ({
      path: r.path,
      name: r.name,
      meta: r.meta,
      component: {
        template: `<div>${String(r.name)}</div>`,
        mounted: () => {
          pageMounts += 1;
        },
      },
    })),
  });
}

beforeEach(() => {
  window.localStorage.clear();
  currentLang.value = 'en';
  capturedCallback = null;
  unlisten.mockReset();
  vi.mocked(listen).mockClear();
});

describe('App tray navigation', () => {
  it('opens the Approve page with the plan hash when tray:navigate fires', async () => {
    const router = makeRouter();
    await router.push('/');
    await router.isReady();

    const wrapper = mount(App, { global: { plugins: [router] } });
    await flushPromises();

    expect(listen).toHaveBeenCalledWith('tray:navigate', expect.any(Function));
    expect(capturedCallback).not.toBeNull();

    const hash = 'deadbeef'.repeat(8);
    capturedCallback!({ payload: { route: '/advanced/approve', hash } });
    await flushPromises();

    expect(router.currentRoute.value.path).toBe('/advanced/approve');
    expect(router.currentRoute.value.query.hash).toBe(hash);

    capturedCallback!({ payload: { route: '/advanced/approve' } });
    await flushPromises();

    expect(router.currentRoute.value.path).toBe('/advanced/approve');
    expect(router.currentRoute.value.query.hash).toBeUndefined();

    wrapper.unmount();
    expect(unlisten).toHaveBeenCalledTimes(1);
  });
});

describe('App shell', () => {
  async function mountAt(path: string) {
    const router = makeRouter();
    await router.push(path);
    await router.isReady();
    const wrapper = mount(App, { global: { plugins: [router] } });
    await flushPromises();
    return { wrapper, router };
  }

  it('lists Smart Scan, History and Settings, and nothing else', async () => {
    const { wrapper } = await mountAt('/');
    const links = wrapper.findAll('nav a').map((a) => a.attributes('data-nav'));
    expect(links).toEqual(['smart-scan', 'history', 'settings']);
    wrapper.unmount();
  });

  // `/` is a prefix of every path, so Smart Scan is current only on its own pages.
  const CURRENT: [path: string, nav: string | null][] = [
    ['/', 'smart-scan'],
    ['/scanning', 'smart-scan'],
    ['/results', 'smart-scan'],
    ['/cleaned', 'smart-scan'],
    ['/history', 'history'],
    ['/settings', 'settings'],
    ['/advanced/approve', 'settings'],
    ['/advanced/doctor', 'settings'],
  ];

  it.each(CURRENT)('marks only $nav as current at $path', async (path, nav) => {
    const { wrapper } = await mountAt(path);
    const marked = wrapper.findAll('nav a[aria-current="page"]').map((a) => a.attributes('data-nav'));
    expect(marked).toEqual(nav === null ? [] : [nav]);
    wrapper.unmount();
  });

  it('says nothing about disk access until the doctor reports it off', async () => {
    const { wrapper } = await mountAt('/');
    expect(wrapper.find('[data-part="permission-chip"]').exists()).toBe(false);
    wrapper.unmount();
  });

  it('keeps theme and language out of the window chrome', async () => {
    const { wrapper } = await mountAt('/');
    expect(wrapper.find('[data-part="sidebar"] [role="radiogroup"]').exists()).toBe(false);
    expect(wrapper.find('[data-part="toolbar"] [role="radiogroup"]').exists()).toBe(false);
    wrapper.unmount();
  });

  it('opens Settings with Command-comma', async () => {
    const { wrapper, router } = await mountAt('/');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: ',', metaKey: true }));
    await flushPromises();
    expect(router.currentRoute.value.name).toBe('settings');
    wrapper.unmount();
  });

  it('reads the page again after a language switch, and names it in the new language', async () => {
    const { wrapper } = await mountAt('/advanced/scan');
    const before = pageMounts;
    await setLanguage('vi');
    await flushPromises();
    expect(setBackendLanguage).toHaveBeenCalledWith('vi');
    expect(pageMounts).toBe(before + 1);
    expect(wrapper.find('[data-testid="page-title"]').text()).toContain('Quét');
    wrapper.unmount();
  });

  it('lets the screen set the toolbar title, subtitle and buttons', async () => {
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        {
          path: '/',
          name: 'results',
          meta: { titleKey: 'app.nav.smartScan' },
          component: defineComponent({
            setup() {
              useToolbarText(() => ({ title: 'We found ~2 GB', subtitle: 'Today at 10:42' }));
              return () =>
                h('div', { 'data-testid': 'page' }, [
                  h(ToolbarActions, null, () => h('button', { 'data-testid': 'rescan' }, 'Rescan')),
                ]);
            },
          }),
        },
        { path: '/history', name: 'history', meta: { titleKey: 'app.nav.history' }, component: { render: () => h('div') } },
      ],
    });
    await router.push('/');
    await router.isReady();
    const wrapper = mount(App, { global: { plugins: [router] } });
    await flushPromises();

    const toolbar = wrapper.get('[data-part="toolbar"]');
    expect(toolbar.get('[data-testid="page-title"]').text()).toBe('We found ~2 GB');
    expect(toolbar.get('[data-testid="page-subtitle"]').text()).toBe('Today at 10:42');
    expect(toolbar.find('[data-part="toolbar-actions"] [data-testid="rescan"]').exists()).toBe(true);

    // The next screen gets its route title back, and no stale subtitle.
    await router.push('/history');
    await flushPromises();
    expect(toolbar.get('[data-testid="page-title"]').text()).toBe('History');
    expect(toolbar.find('[data-testid="page-subtitle"]').exists()).toBe(false);
    wrapper.unmount();
  });

  it('names the page in the window toolbar and moves the page actions there', async () => {
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        {
          path: '/',
          name: 'settings',
          meta: { titleKey: 'app.nav.settings' },
          component: {
            render: () =>
              h(
                'div',
                { 'data-testid': 'page' },
                h(PageHeader, { title: 'Settings', subtitle: 'Options of the app' }, {
                  actions: () => h('button', { 'data-testid': 'page-action' }, 'Scan now'),
                }),
              ),
          },
        },
      ],
    });
    await router.push('/');
    await router.isReady();
    const wrapper = mount(App, { global: { plugins: [router] } });
    await flushPromises();

    const toolbar = wrapper.get('[data-part="toolbar"]');
    expect(toolbar.get('h1').text()).toBe('Settings');
    expect(toolbar.attributes('data-tauri-drag-region')).toBeDefined();
    expect(toolbar.find('[data-part="toolbar-actions"] [data-testid="page-action"]').exists()).toBe(true);
    // The page keeps its subtitle but not a second title.
    const page = wrapper.get('[data-testid="page"]');
    expect(page.text()).toContain('Options of the app');
    expect(page.find('h1').exists()).toBe(false);
    expect(wrapper.findAll('h1')).toHaveLength(1);
    wrapper.unmount();
  });
});
