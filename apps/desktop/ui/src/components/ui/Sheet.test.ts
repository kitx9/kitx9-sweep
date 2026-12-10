import { mount } from '@vue/test-utils';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { nextTick } from 'vue';
import Sheet from './Sheet.vue';

const mounted: { unmount: () => void }[] = [];
afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount();
  document.body.innerHTML = '';
});

function open(props: Record<string, unknown> = {}, actions = '<button>Cancel</button><button>Confirm</button>') {
  const w = mount(Sheet, {
    props: { title: 'Undo this run?', ...props },
    slots: { default: '<p>Body text</p>', actions },
    attachTo: document.body,
  });
  mounted.push(w);
  return w;
}

function escape() {
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
}

describe('Sheet', () => {
  it('is a modal dialog named by its title', () => {
    const w = open();
    const dialog = w.get('[role="dialog"]');
    expect(dialog.attributes('aria-modal')).toBe('true');
    const title = w.get('h2');
    expect(title.text()).toBe('Undo this run?');
    expect(dialog.attributes('aria-labelledby')).toBe(title.attributes('id'));
    expect(dialog.text()).toContain('Body text');
    expect(dialog.findAll('button').map((b) => b.text())).toEqual(['Cancel', 'Confirm']);
  });

  it('moves focus into the sheet and gives it back on close', async () => {
    const opener = document.createElement('button');
    document.body.appendChild(opener);
    opener.focus();
    const w = open();
    await nextTick();
    expect(w.get('[role="dialog"]').element.contains(document.activeElement)).toBe(true);
    w.unmount();
    mounted.pop();
    expect(document.activeElement).toBe(opener);
  });

  it('focuses a text field first when there is one', async () => {
    const w = open({}, '<button>Cancel</button><input id="code" />');
    await nextTick();
    expect(document.activeElement).toBe(w.get('#code').element);
  });

  it('focuses the default button before anything else', async () => {
    const w = open({}, '<input /><button>Cancel</button><button id="go" data-autofocus>Move</button>');
    await nextTick();
    expect(document.activeElement).toBe(w.get('#go').element);
  });

  it('starts on the primary button, so Return never presses the one that dismisses', async () => {
    const w = open({}, '<button>Not now</button><button id="go" data-variant="primary">Open</button>');
    await nextTick();
    expect(document.activeElement).toBe(w.get('#go').element);
  });

  it('starts on Cancel when the action is destructive', async () => {
    const w = open({}, '<button id="no" data-variant="secondary">Cancel</button><button data-variant="danger">Empty</button>');
    await nextTick();
    expect(document.activeElement).toBe(w.get('#no').element);
  });

  it('sits in the middle of the window, under no toolbar', () => {
    const scrim = open().get('[data-part="sheet-scrim"]').classes();
    expect(scrim).toEqual(expect.arrayContaining(['fixed', 'inset-0', 'items-center', 'justify-center']));
    expect(scrim.filter((c) => c.startsWith('mac:'))).toEqual([]);
  });

  it('fades away after it is closed, as a picture that is no longer a dialog', () => {
    vi.useFakeTimers();
    const w = open();
    w.unmount();
    mounted.pop();
    const ghost = document.body.querySelector('[data-part="sheet-leaving"]')!;
    expect(ghost.textContent).toContain('Body text');
    expect(ghost.hasAttribute('inert')).toBe(true);
    expect(document.body.querySelector('[role="dialog"], [aria-modal]')).toBeNull();
    vi.advanceTimersByTime(300);
    expect(document.body.querySelector('[data-part="sheet-leaving"]')).toBeNull();
    vi.useRealTimers();
  });

  it('closes on Escape and on a click outside', async () => {
    const w = open();
    escape();
    expect(w.emitted('close')).toHaveLength(1);
    await w.get('[data-part="sheet-scrim"]').trigger('mousedown');
    expect(w.emitted('close')).toHaveLength(2);
    // A click inside does not close it.
    await w.get('[role="dialog"]').trigger('mousedown');
    expect(w.emitted('close')).toHaveLength(2);
  });

  it('stays open while not dismissible', async () => {
    const w = open({ dismissible: false });
    escape();
    await w.get('[data-part="sheet-scrim"]').trigger('mousedown');
    expect(w.emitted('close')).toBeUndefined();
  });

  it('keeps Escape from reaching listeners behind it', () => {
    let behind = 0;
    const onKey = () => (behind += 1);
    window.addEventListener('keydown', onKey);
    open();
    escape();
    window.removeEventListener('keydown', onKey);
    expect(behind).toBe(0);
  });

  it('keeps Tab inside the sheet', async () => {
    const w = open();
    await nextTick();
    const [cancel, confirm] = w.get('[role="dialog"]').findAll('button');
    (confirm!.element as HTMLElement).focus();
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', cancelable: true }));
    expect(document.activeElement).toBe(cancel!.element);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, cancelable: true }));
    expect(document.activeElement).toBe(confirm!.element);
  });
});
