import type { Lang, PlanAction, PlanItemView } from '../api/types.gen';
import { t } from '../i18n';

const MINUTE_MS = 60_000;
const HOUR_MS = 3_600_000;
const DAY_MS = 86_400_000;

export function shortHash(hash: string): string {
  return hash.slice(0, 12);
}

export function formatPathWithTilde(path: string, homeDir?: string | null): string {
  if (homeDir) {
    const trimmed = homeDir.replace(/[/\\]+$/, '');
    if (trimmed.length > 0 && path.startsWith(trimmed)) {
      const rest = path.slice(trimmed.length);
      if (rest.length === 0 || rest.startsWith('/') || rest.startsWith('\\')) {
        return `~${rest}`;
      }
    }
  }
  const fallback = path.match(/^(\/Users\/[^/]+|\/home\/[^/]+|[A-Za-z]:\\Users\\[^\\]+)(?=$|[/\\])/);
  if (fallback && fallback[1]) {
    return `~${path.slice(fallback[1].length)}`;
  }
  return path;
}

export function formatLocalTime(timestampMs: number, lang: Lang): string {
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
