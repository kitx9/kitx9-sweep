import type { RunSummary, UndoReport } from '../../api/runs';
import type { ApprovedBy, RunEntry, TrashTicket } from '../../api/types.gen';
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

/** An entry that moved something to the Trash; its ticket says where it is now. */
export interface TrashedEntry {
  itemId: string;
  /** The item's own name: the last part of where it was. */
  title: string;
  bytes: number;
  /**
   * What "Show in folder" opens: the item inside the Trash, or at its
   * original place once undone. `null` once it is gone for good.
   */
  revealPath: string | null;
}

/** The last part of a path, whichever separator it uses. */
export function baseName(path: string): string {
  const trimmed = path.replace(/[/\\]+$/, '');
  const cut = Math.max(trimmed.lastIndexOf('/'), trimmed.lastIndexOf('\\'));
  return cut >= 0 && cut < trimmed.length - 1 ? trimmed.slice(cut + 1) : trimmed || path;
}

export function ticketRevealPath(ticket: TrashTicket): string | null {
  switch (ticket.state?.kind ?? 'in_trash') {
    case 'in_trash':
      return ticket.trash_path;
    case 'restored':
      return ticket.original_path;
    default:
      return null;
  }
}

/** The items of a run that were moved to the Trash, as History lists them. */
export function trashedEntries(entries: readonly RunEntry[]): TrashedEntry[] {
  const out: TrashedEntry[] = [];
  for (const entry of entries) {
    if (entry.outcome !== 'trashed') continue;
    out.push({
      itemId: entry.item_id,
      title: baseName(entry.ticket.original_path || entry.path),
      bytes: entry.ticket.bytes_reclaimable,
      revealPath: ticketRevealPath(entry.ticket),
    });
  }
  return out;
}
