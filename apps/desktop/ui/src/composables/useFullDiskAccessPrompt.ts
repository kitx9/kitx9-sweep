import { ref, readonly } from 'vue';
import { getFullDiskAccess } from '../api/system';
import { useWindowLook } from './useWindowLook';

export const FDA_DISMISSED_KEY = 'kitx9-sweep.fda-dismissed';

const visible = ref(false);

function wasDismissed(): boolean {
  try {
    return window.localStorage.getItem(FDA_DISMISSED_KEY) === '1';
  } catch {
    return false;
  }
}

function remember(): void {
  try {
    window.localStorage.setItem(FDA_DISMISSED_KEY, '1');
  } catch {
    // Storage can be unavailable; the sheet then asks again next launch.
  }
}

/**
 * The first-run Full Disk Access sheet: shown once per install, only on
 * macOS and only while access is denied. "Not now" is remembered.
 */
export function useFullDiskAccessPrompt() {
  const { look } = useWindowLook();

  /** Decides whether to show the sheet. Never throws. */
  async function start(): Promise<void> {
    if (look.value.os !== 'macos' || wasDismissed()) {
      return;
    }
    try {
      visible.value = (await getFullDiskAccess()) === 'denied';
    } catch {
      // The probe could not run: stay quiet rather than nag.
    }
  }

  /** "Not now": hides the sheet for good. */
  function dismiss(): void {
    remember();
    visible.value = false;
  }

  /** The sidebar chip: shows the sheet again, even after "Not now". */
  function open(): void {
    visible.value = true;
  }

  /** Access was granted: hides the sheet without a dismissal flag. */
  function finish(): void {
    visible.value = false;
  }

  return { visible: readonly(visible), start, open, dismiss, finish };
}
