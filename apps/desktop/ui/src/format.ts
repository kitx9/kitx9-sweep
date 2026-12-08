import { ref } from 'vue';
import { getHomeDir } from './api/app';
import type { PlanAction, PlanItemView } from './api/types.gen';
import { t } from './i18n';

const MINUTE_MS = 60_000;
const HOUR_MS = 3_600_000;
const DAY_MS = 86_400_000;

export function shortHash(hash: string): string {
  return hash.slice(0, 12);
}

const SIZE_UNITS = ['KB', 'MB', 'GB', 'TB'];
/** Digits after the point for each unit, as Finder shows them: 12 KB, 1.5 MB, 882.9 MB, 1.04 GB. */
const SIZE_DIGITS = [0, 1, 2, 2];

/**
 * A size in decimal units the way Finder shows it: 842 MiB is "882.9 MB". The
 * other surfaces keep the binary units of `formatBytes` (i18n).
 */
export function formatSize(bytes: number): string {
  if (bytes < 1000) {
    return `${bytes} B`;
  }
  let unit = 0;
  while (unit < SIZE_UNITS.length - 1 && bytes >= 1000 ** (unit + 2)) {
    unit += 1;
  }
  for (;;) {
    // Rounding on the byte count keeps 1,450,000 bytes at "1.5 MB", where
    // rounding the float itself would give "1.4 MB".
    const digits = SIZE_DIGITS[unit];
    const ticks = Math.round(bytes / 10 ** (3 * (unit + 1) - digits));
    // 999.5 KB rounds to 1000 KB, which is shown as 1 MB.
    if (ticks < 10 ** (digits + 3) || unit === SIZE_UNITS.length - 1) {
      return `${ticks / 10 ** digits} ${SIZE_UNITS[unit]}`;
    }
    unit += 1;
  }
}

/** Home directory reported by the backend; used to shorten paths to `~`. */
export const homeDir = ref<string | null>(null);

export async function initHomeDir(): Promise<void> {
  try {
    homeDir.value = await getHomeDir();
  } catch {
    homeDir.value = null;
  }
}

/** Shortens a path under the home directory to `~`. Never guesses the home from OS patterns. */
export function formatPath(path: string, home: string | null | undefined = homeDir.value): string {
  if (home) {
    const trimmed = home.replace(/[/\\]+$/, '');
    if (trimmed.length > 0 && path.startsWith(trimmed)) {
      const rest = path.slice(trimmed.length);
      if (rest.length === 0 || rest.startsWith('/') || rest.startsWith('\\')) {
        return `~${rest}`;
      }
    }
  }
  return path;
}

/**
 * Local time with its UTC offset, `2026-12-07 06:00 +07:00`: the same text the
 * CLI and the TUI show (see docs/development/conventions.md). The offset is
 * the one in force at `timestampMs`.
 */
export function formatTime(timestampMs: number): string {
  const d = new Date(timestampMs);
  const two = (n: number) => String(Math.abs(n)).padStart(2, '0');
  const offsetMin = -d.getTimezoneOffset();
  const sign = offsetMin < 0 ? '-' : '+';
  const date = `${String(d.getFullYear()).padStart(4, '0')}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
  const time = `${two(d.getHours())}:${two(d.getMinutes())}`;
  return `${date} ${time} ${sign}${two(Math.trunc(Math.abs(offsetMin) / 60))}:${two(Math.abs(offsetMin) % 60)}`;
}

export function formatRelativeExpiry(expiresAtMs: number, nowMs: number = Date.now()): string {
  const diff = expiresAtMs - nowMs;
  if (diff > 0) {
    if (diff < MINUTE_MS) {
      return t('plan.relative.inLessThanMinute');
    }
    if (diff < HOUR_MS) {
      return t('plan.relative.inMinutes', { n: Math.floor(diff / MINUTE_MS) });
    }
    return t('plan.relative.inHours', { n: Math.floor(diff / HOUR_MS) });
  }
  const ago = Math.abs(diff);
  if (ago < MINUTE_MS) {
    return t('plan.relative.expiredJustNow');
  }
  if (ago < HOUR_MS) {
    return t('plan.relative.expiredMinutesAgo', { n: Math.floor(ago / MINUTE_MS) });
  }
  if (ago < DAY_MS) {
    return t('plan.relative.expiredHoursAgo', { n: Math.floor(ago / HOUR_MS) });
  }
  return t('plan.relative.expiredDaysAgo', { n: Math.floor(ago / DAY_MS) });
}

export function formatNativeCommand(action: PlanAction): string | null {
  if (action.kind !== 'native_command') {
    return null;
  }
  return [action.program, ...action.args].join(' ');
}

/**
 * Places non-undoable items (native commands) first while preserving relative
 * order within each group.
 */
export function sortPlanItems(items: PlanItemView[]): PlanItemView[] {
  const notUndoable: PlanItemView[] = [];
  const undoable: PlanItemView[] = [];
  for (const item of items) {
    if (!item.undoable || item.action.kind === 'native_command') {
      notUndoable.push(item);
    } else {
      undoable.push(item);
    }
  }
  return [...notUndoable, ...undoable];
}

const DECIMAL_UNITS = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];

/**
 * A byte count in decimal units (1 KB = 1000 bytes), the way file managers
 * show sizes, with three significant digits: 842 MiB reads `883 MB`.
 */
export function formatDecimalBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return '0 B';
  }
  if (bytes < 1000) {
    return `${Math.floor(bytes)} B`;
  }
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < DECIMAL_UNITS.length - 1) {
    value /= 1000;
    unit += 1;
  }
  const digits = value >= 100 ? 0 : value >= 10 ? 1 : 2;
  let text = value.toFixed(digits);
  // `999.6 KB` rounds to `1000 KB`: carry it into the next unit instead.
  if (text === '1000' && unit < DECIMAL_UNITS.length - 1) {
    unit += 1;
    text = '1.00';
  }
  return `${text} ${DECIMAL_UNITS[unit]}`;
}
