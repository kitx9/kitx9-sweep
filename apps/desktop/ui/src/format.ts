import { ref } from 'vue';
import { getHomeDir } from './api/app';
import type { Lang, PlanAction, PlanItemView } from './api/types.gen';
import { currentLang, t } from './i18n';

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

/** Local time in the app language (never the OS locale). */
export function formatTime(timestampMs: number, lang: Lang = currentLang.value): string {
  const locale = lang === 'vi' ? 'vi-VN' : 'en-US';
  return new Intl.DateTimeFormat(locale, {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(new Date(timestampMs));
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
  if (action.kind !== 'native-command') {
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
    if (!item.undoable || item.action.kind === 'native-command') {
      notUndoable.push(item);
    } else {
      undoable.push(item);
    }
  }
  return [...notUndoable, ...undoable];
}
