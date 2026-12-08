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

const SIZE_UNITS = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];

/**
 * The one size formatter of the app: decimal units (1 KB = 1000 bytes) the
 * way Finder shows them, with three significant digits and no trailing zeros.
 * 842 MiB reads `883 MB`; 1,043,000,000 bytes read `1.04 GB`.
 */
export function formatSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return '0 B';
  }
  if (bytes < 1000) {
    return `${Math.floor(bytes)} B`;
  }
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < SIZE_UNITS.length - 1) {
    value /= 1000;
    unit += 1;
  }
  const digits = value >= 100 ? 0 : value >= 10 ? 1 : 2;
  let text = value.toFixed(digits);
  // `999.6 KB` rounds to `1000 KB`: carry it into the next unit instead.
  if (text === '1000' && unit < SIZE_UNITS.length - 1) {
    unit += 1;
    text = '1';
  }
  return `${text.includes('.') ? text.replace(/\.?0+$/, '') : text} ${SIZE_UNITS[unit]}`;
}

/**
 * A size measured by a scan: an estimate until it is cleaned, so it keeps its
 * `~` (pass `estimate: false` for a scan size the engine measured exactly).
 * Sizes that are known (moved, in Trash, free) use `formatSize`.
 */
export function formatEstimate(bytes: number, estimate = true): string {
  return `${estimate ? '~' : ''}${formatSize(bytes)}`;
}
