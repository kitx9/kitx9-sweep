import { invoke } from '@tauri-apps/api/core';
import { readonly, ref } from 'vue';

/** The OS the window chrome is styled for. */
export type WindowOs = 'macos' | 'windows' | 'linux';

/** What the `window_look` command reports (see src-tauri/src/chrome.rs). */
export interface WindowLook {
  os: WindowOs;
  /** A system material shows through the transparent sidebar. */
  translucent: boolean;
}

const look = ref<WindowLook>({ os: 'linux', translucent: false });

function isOs(value: unknown): value is WindowOs {
  return value === 'macos' || value === 'windows' || value === 'linux';
}

/** A first guess from the user agent, so the first frame has the right layout. */
export function guessOs(userAgent: string): WindowOs {
  if (/Mac/i.test(userAgent)) {
    return 'macos';
  }
  if (/Windows/i.test(userAgent)) {
    return 'windows';
  }
  return 'linux';
}

function paint(): void {
  const root = document.documentElement;
  root.dataset.os = look.value.os;
  if (look.value.translucent) {
    root.dataset.translucent = '';
  } else {
    delete root.dataset.translucent;
  }
}

/** Writes `look` to <html data-os data-translucent>. */
export function applyWindowLook(next: WindowLook): void {
  look.value = { os: next.os, translucent: next.translucent };
  paint();
}

/**
 * Paints a guess at once (opaque, OS from the user agent), then asks the
 * backend, which knows whether the OS material is really behind the window.
 * Outside the Tauri runtime (tests, the screenshot page without a mock) the
 * guess stays.
 */
export async function initWindowLook(): Promise<void> {
  applyWindowLook({ os: guessOs(navigator.userAgent), translucent: false });
  try {
    const reported = await invoke<WindowLook>('window_look');
    if (reported && isOs(reported.os)) {
      applyWindowLook({ os: reported.os, translucent: reported.translucent === true });
    }
  } catch {
    // Not running inside Tauri: keep the guess.
  }
}

export function useWindowLook() {
  return { look: readonly(look) };
}
