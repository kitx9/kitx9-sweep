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

vi.mock('./api/plans', () => ({
  listPlans: vi.fn(async () => []),
}));

import { listen } from '@tauri-apps/api/event';
import { routes } from './router';
import { listPlans, type DesktopPlanView } from './api/plans';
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

function plan(status: DesktopPlanView['status'], n: number): DesktopPlanView {
  return { plan_hash: `${n}`.repeat(64).slice(0, 64), status } as DesktopPlanView;
}

beforeEach(() => {
  window.localStorage.clear();
  currentLang.value = 'en';
  vi.mocked(listPlans).mockReset();
  vi.mocked(listPlans).mockResolvedValue([]);
  capturedCallback = null;
  unlisten.mockReset();
  vi.mocked(listen).mockClear();
});

describe('App tray navigation', () => {
  it('navigates to approve page with hash when tray:navigate fires', async () => {
    const router = makeRouter();
    await router.push('/');
    await router.isReady();

    const wrapper = mount(App, { global: { plugins: [router] } });
    await flushPromises();

    expect(listen).toHaveBeenCalledWith('tray:navigate', expect.any(Function));
    expect(capturedCallback).not.toBeNull();

    const hash = 'deadbeef'.repeat(8);
    capturedCallback!({ payload: { route: '/approve', hash } });
    await flushPromises();

    expect(router.currentRoute.value.name).toBe('approve');
    expect(router.currentRoute.value.query.hash).toBe(hash);

    capturedCallback!({ payload: { route: '/approve' } });
    await flushPromises();

    expect(router.currentRoute.value.name).toBe('approve');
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

  it('groups the sidebar and marks the current page', async () => {
    const { wrapper } = await mountAt('/runs');
    const links = wrapper.findAll('nav a').map((a) => a.attributes('data-nav'));
    expect(links).toEqual(['home', 'scan', 'plan', 'approve', 'runs', 'doctor', 'settings']);
    expect(wrapper.find('[data-nav="runs"]').attributes('aria-current')).toBe('page');
    expect(wrapper.find('[data-nav="home"]').attributes('aria-current')).toBeUndefined();
    expect(wrapper.find('[data-testid="page-title"]').text()).toContain('Runs');
    wrapper.unmount();
  });

  it('shows how many plans wait for approval, from list_plans', async () => {
    vi.mocked(listPlans).mockResolvedValue([
      plan('pending', 1),
      plan('pending', 2),
      plan('approved', 3),
      plan('expired', 4),
    ]);
    const { wrapper } = await mountAt('/');
    const badge = wrapper.find('[data-testid="approve-badge"]');
    expect(badge.text()).toBe('2');
    expect(badge.attributes('aria-label')).toBe('2 plans waiting for approval');
    wrapper.unmount();
  });

  it('shows no badge when nothing waits or the plans cannot be read', async () => {
    vi.mocked(listPlans).mockResolvedValue([plan('applied', 1)]);
    const first = await mountAt('/');
    expect(first.wrapper.find('[data-testid="approve-badge"]').exists()).toBe(false);
    first.wrapper.unmount();

    vi.mocked(listPlans).mockRejectedValue({ code: 'io', message: 'boom' });
    const second = await mountAt('/');
    expect(second.wrapper.find('[data-testid="approve-badge"]').exists()).toBe(false);
    second.wrapper.unmount();
  });

  it('shows the permission as not checked until the doctor reports', async () => {
    const { wrapper } = await mountAt('/');
    expect(wrapper.find('[data-status]').attributes('data-status')).toBe('unknown');
    wrapper.unmount();
  });

  it('switches the language from the sidebar footer, tells the backend and reads the page again', async () => {
    const { wrapper } = await mountAt('/scan');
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
          name: 'home',
          meta: { titleKey: 'app.nav.home' },
          component: {
            render: () =>
              h(
                'div',
                { 'data-testid': 'page' },
                h(PageHeader, { title: 'Home', subtitle: 'What is on this disk' }, {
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
    expect(toolbar.get('h1').text()).toBe('Home');
    expect(toolbar.attributes('data-tauri-drag-region')).toBeDefined();
    expect(toolbar.find('[data-part="toolbar-actions"] [data-testid="page-action"]').exists()).toBe(true);
    // The page keeps its subtitle but not a second title.
    const page = wrapper.get('[data-testid="page"]');
    expect(page.text()).toContain('What is on this disk');
    expect(page.find('h1').exists()).toBe(false);
    expect(wrapper.findAll('h1')).toHaveLength(1);
    wrapper.unmount();
  });
});
