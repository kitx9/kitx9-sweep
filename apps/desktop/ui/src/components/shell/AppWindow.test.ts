import { flushPromises, mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import { h } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { PermissionHealth } from '../../composables/useHealth';
import AppWindow from './AppWindow.vue';

async function mountWindow(permission: PermissionHealth, slots: Record<string, () => unknown> = {}) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', name: 'smart-scan', component: { render: () => h('div') } }],
  });
  await router.push('/');
  await router.isReady();
  const wrapper = mount(AppWindow, {
    props: { title: 'Smart Scan', permission },
    slots,
    global: { plugins: [router] },
  });
  await flushPromises();
  return wrapper;
}

describe('AppWindow', () => {
  it.each(['ok', 'unknown'] as const)('shows no disk access chip when access is %s', async (permission) => {
    const wrapper = await mountWindow(permission);
    expect(wrapper.find('[data-part="permission-chip"]').exists()).toBe(false);
    wrapper.unmount();
  });

  it('shows the chip only while access is off, and opens the sheet from it', async () => {
    const wrapper = await mountWindow('missing');
    const chip = wrapper.get('[data-part="permission-chip"]');
    expect(chip.text()).toBe('Full Disk Access is off');
    await chip.trigger('click');
    expect(wrapper.emitted('open-access')).toHaveLength(1);
    wrapper.unmount();
  });

  it('puts the title, the subtitle and the actions in one toolbar that drags the window', async () => {
    const wrapper = await mountWindow('ok', {
      actions: () => h('button', { 'data-testid': 'stop' }, 'Stop'),
      default: () => h('p', { 'data-testid': 'content' }, 'Body'),
    });
    await wrapper.setProps({ subtitle: 'Last scan today' });
    const toolbar = wrapper.get('[data-part="toolbar"]');
    expect(toolbar.attributes('data-tauri-drag-region')).toBeDefined();
    expect(toolbar.get('h1').text()).toBe('Smart Scan');
    expect(toolbar.get('[data-testid="page-subtitle"]').text()).toBe('Last scan today');
    expect(toolbar.find('[data-part="toolbar-actions"] [data-testid="stop"]').exists()).toBe(true);
    expect(wrapper.get('main [data-testid="content"]').text()).toBe('Body');
    wrapper.unmount();
  });

  it('lets a screen replace the title block', async () => {
    const wrapper = await mountWindow('ok', { title: () => h('span', { 'data-testid': 'custom' }, 'Custom') });
    expect(wrapper.find('[data-part="toolbar-title"] [data-testid="custom"]').exists()).toBe(true);
    expect(wrapper.find('[data-testid="page-title"]').exists()).toBe(false);
    wrapper.unmount();
  });
});
