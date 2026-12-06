import { invoke } from '@tauri-apps/api/core';
import type {
  ApprovedBy,
  ItemId,
  PlanHash,
  RunEntry,
  RunId,
  RunStatus,
  Timestamp,
} from './types.gen';

export interface RunSummary {
  id: RunId;
  started_at: Timestamp;
  finished_at?: Timestamp | null;
  plan_hash: PlanHash;
  approved_by?: ApprovedBy | null;
  items: number;
  freed: number;
  pending_trash: number;
  status: RunStatus;
  undone: boolean;
}

export interface RunDetail extends RunSummary {
  schema: string;
  entries: RunEntry[];
}

export type UndoOutcome =
  | { outcome: 'restored' }
  | { outcome: 'gone' }
  | { outcome: 'not-undoable' }
  | { outcome: 'nothing-to-undo' }
  | { outcome: 'failed'; detail: string };

export type UndoEntry = {
  item_id: ItemId;
  path: string;
} & UndoOutcome;

export interface UndoReport {
  schema: string;
  run_id: RunId;
  status: RunStatus;
  restored_count: number;
  gone_count: number;
  not_undoable_count: number;
  failed_count: number;
  entries: UndoEntry[];
}

export interface PurgeOptions {
  now?: boolean;
  retentionHours?: number;
}

export interface PurgeReport {
  schema: string;
  purged_items: number;
  freed_bytes: number;
  skipped_young: number;
}

export function listRuns(): Promise<RunSummary[]> {
  return invoke<RunSummary[]>('runs');
}

export function getRunDetail(runId: string): Promise<RunDetail> {
  return invoke<RunDetail>('run_detail', { runId });
}

export function undoRun(runId: string): Promise<UndoReport> {
  return invoke<UndoReport>('undo', { runId });
}

export function purgeTrash(options: PurgeOptions = {}): Promise<PurgeReport> {
  const args: Record<string, unknown> = {};
  if (options.now !== undefined) {
    args.now = options.now;
  }
  if (options.retentionHours !== undefined) {
    args.retentionHours = options.retentionHours;
  }
  return invoke<PurgeReport>('purge', args);
}
