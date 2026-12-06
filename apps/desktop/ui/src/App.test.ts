import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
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
  getHomeDir: vi.fn(async () => null),
}));

import { listen } from '@tauri-apps/api/event';
import App from './App.vue';

function makeRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', name: 'scan', component: { template: '<div>scan</div>' } },
      { path: '/plan', name: 'plan', component: { template: '<div>plan</div>' } },
      { path: '/approve', name: 'approve', component: { template: '<div>approve</div>' } },
      { path: '/runs', name: 'runs', component: { template: '<div>runs</div>' } },
    ],
  });
}

beforeEach(() => {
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
