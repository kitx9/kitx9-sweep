import type { RunSummary, UndoReport } from '../../api/runs';
import type { ApprovedBy } from '../../api/types.gen';
import { formatTime } from '../../format';
import { currentLang, t, tp } from '../../i18n';

const MINUTE_MS = 60_000;
const HOUR_MS = 3_600_000;
const DAY_MS = 86_400_000;
const MONTH_MS = 30 * DAY_MS;

export function formatRelativeDate(timestampMs: number, nowMs: number = Date.now()): string {
  const ago = Math.max(0, nowMs - timestampMs);
  if (ago < MINUTE_MS) {
    return t('history.relative.justNow');
  }
  if (ago < HOUR_MS) {
    return tp('history.relative.minutesAgo', Math.floor(ago / MINUTE_MS));
  }
  if (ago < DAY_MS) {
    return tp('history.relative.hoursAgo', Math.floor(ago / HOUR_MS));
  }
  if (ago < 2 * DAY_MS) {
    return t('history.relative.yesterday');
  }
  if (ago < MONTH_MS) {
    return tp('history.relative.daysAgo', Math.floor(ago / DAY_MS));
  }
  try {
    return new Intl.DateTimeFormat(currentLang.value, {
      year: 'numeric',
      month: 'short',
      day: 'numeric',
    }).format(new Date(timestampMs));
  } catch {
    return formatTime(timestampMs);
  }
}

export function approvalLabelKey(approvedBy: ApprovedBy | null | undefined): string | null {
  switch (approvedBy) {
    case 'gui':
      return 'history.approved.app';
    case 'tty':
    case 'tui':
      return 'history.approved.agentCode';
    case 'policy':
      return 'history.approved.autoApprove';
    default:
      return null;
  }
}

export function canUndoRun(run: RunSummary): boolean {
  return !run.undone && run.pending_trash > 0;
}

export function movedBytesForRun(run: RunSummary): number {
  return run.pending_trash + run.freed;
}

export function formatUndoOutcomeLines(report: UndoReport): string[] {
  const lines: string[] = [];
  if (report.restored_count > 0) {
    lines.push(tp('history.undo.restored', report.restored_count));
  }
  if (report.gone_count > 0) {
    lines.push(tp('history.undo.gone', report.gone_count));
  }
  if (report.not_undoable_count > 0) {
    lines.push(tp('history.undo.notUndoable', report.not_undoable_count));
  }
  if (report.skipped_count > 0) {
    lines.push(tp('history.undo.skipped', report.skipped_count));
  }
  if (report.failed_count > 0) {
    lines.push(tp('history.undo.failed', report.failed_count));
  }
  if (lines.length === 0) {
    lines.push(t('history.undo.nothing'));
  }
  return lines;
}
