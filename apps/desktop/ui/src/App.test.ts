import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { h } from 'vue';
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
import PageHeader from './components/ui/PageHeader.vue';
import { setLanguage as setBackendLanguage } from './api/app';
import { currentLang } from './i18n';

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
    ['/cleaned', 'history'],
    ['/history', 'history'],
    ['/settings', 'settings'],
    ['/advanced/approve', null],
  ];

  it.each(CURRENT)('marks only $nav as current at $path', async (path, nav) => {
    const { wrapper } = await mountAt(path);
    const marked = wrapper.findAll('nav a[aria-current="page"]').map((a) => a.attributes('data-nav'));
    expect(marked).toEqual(nav === null ? [] : [nav]);
    wrapper.unmount();
  });

  it('shows the permission as not checked until the doctor reports', async () => {
    const { wrapper } = await mountAt('/');
    expect(wrapper.find('[data-status]').attributes('data-status')).toBe('unknown');
    wrapper.unmount();
  });

  it('switches the language from the sidebar footer, tells the backend and reads the page again', async () => {
    const { wrapper } = await mountAt('/advanced/scan');
    const before = pageMounts;
    await wrapper.find('[role="radio"][data-value="vi"]').trigger('click');
    await flushPromises();
    expect(currentLang.value).toBe('vi');
    expect(setBackendLanguage).toHaveBeenCalledWith('vi');
    expect(pageMounts).toBe(before + 1);
    expect(wrapper.find('[data-testid="page-title"]').text()).toContain('Quét');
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

    const toolbar = wrapper.get('header');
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
