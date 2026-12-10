import type { RunSummary, UndoReport } from '../../api/runs';
import type { ApprovedBy, PlanItemView, Risk, RunEntry, TrashTicket } from '../../api/types.gen';
import { formatTime } from '../../format';
import { currentLang, t, tp } from '../../i18n';
import { projectParts } from '../results/project';

export type DaySection = 'today' | 'yesterday' | 'earlier';

const SECTIONS: readonly DaySection[] = ['today', 'yesterday', 'earlier'];

/** Which day heading a run goes under, by the local calendar. */
export function daySection(timestampMs: number, nowMs: number = Date.now()): DaySection {
  const midnight = new Date(nowMs);
  midnight.setHours(0, 0, 0, 0);
  if (timestampMs >= midnight.getTime()) {
    return 'today';
  }
  // Stepping the date, not subtracting 24 hours: a day with a clock change is
  // longer or shorter.
  midnight.setDate(midnight.getDate() - 1);
  return timestampMs >= midnight.getTime() ? 'yesterday' : 'earlier';
}

/** The runs under their day headings, in the order given; empty days are left out. */
export function groupByDay(
  runs: readonly RunSummary[],
  nowMs: number = Date.now(),
): { section: DaySection; runs: RunSummary[] }[] {
  return SECTIONS.map((section) => ({
    section,
    runs: runs.filter((run) => daySection(run.started_at, nowMs) === section),
  })).filter((group) => group.runs.length > 0);
}

/** The time of day under Today and Yesterday, the date for anything earlier. */
export function formatRunTime(timestampMs: number, nowMs: number = Date.now()): string {
  const date = new Date(timestampMs);
  const options: Intl.DateTimeFormatOptions =
    daySection(timestampMs, nowMs) === 'earlier'
      ? {
          month: 'short',
          day: 'numeric',
          ...(date.getFullYear() === new Date(nowMs).getFullYear() ? {} : { year: 'numeric' }),
        }
      : { hour: 'numeric', minute: '2-digit' };
  try {
    return new Intl.DateTimeFormat(currentLang.value, options).format(date);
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

/** Where the files of a run are now, as the row's capsule says it. */
export type RunState = 'inTrash' | 'restored' | 'emptied' | 'failed';

export function runState(run: RunSummary): RunState {
  if (run.undone) {
    return 'restored';
  }
  if (run.pending_trash > 0) {
    return 'inTrash';
  }
  return run.status === 'failed' ? 'failed' : 'emptied';
}

export function canUndoRun(run: RunSummary): boolean {
  return runState(run) === 'inTrash';
}

/**
 * What the summary of a run still counts: bytes in the Trash plus bytes freed
 * by a tool's own command. It is 0 once everything was restored or emptied;
 * the run's entries then still know the size (see `movedBytesForEntries`).
 */
export function movedBytesForRun(run: RunSummary): number {
  return run.pending_trash + run.freed;
}

export function movedBytesForEntries(entries: readonly RunEntry[]): number {
  return trashedEntries(entries).reduce((sum, item) => sum + item.bytes, 0);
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

/** One line of an expanded run. */
export interface HistoryItem extends TrashedEntry {
  /** From the run's plan; `null` when the plan is no longer stored. */
  risk: Risk | null;
}

/**
 * The entries of a run named the way the scan named them. A run only records
 * paths; its plan says what each item is and how risky it was. A project build
 * folder reads `project/folder`, since many share the same title.
 */
export function historyItems(
  entries: readonly RunEntry[],
  planItems: readonly PlanItemView[],
): HistoryItem[] {
  const planned = new Map(planItems.map((item) => [item.id, item]));
  return trashedEntries(entries).map((entry) => {
    const item = planned.get(entry.itemId);
    if (!item) {
      return { ...entry, risk: null };
    }
    let title = item.title || entry.title;
    if (item.category === 'project_build') {
      const project = projectParts(item.path);
      title = `${project.name}/${project.kind}`;
    }
    return { ...entry, title, risk: item.risk };
  });
}
