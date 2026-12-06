import { invoke } from '@tauri-apps/api/core';
import type {
  PurgeReportView,
  RunDetailView,
  RunSummaryView,
  RunsView,
  UndoEntryView,
  UndoReportView,
} from './types.gen';

// The run, undo and purge documents are generated from the core schemas
// (`runs`, `run-detail`, `undo`, `purge`); these aliases keep the page names.
export type RunSummary = RunSummaryView;
export type RunDetail = RunDetailView;
export type UndoEntry = UndoEntryView;
export type UndoReport = UndoReportView;
export type PurgeReport = PurgeReportView;

export async function listRuns(): Promise<RunSummary[]> {
  const view = await invoke<RunsView>('runs');
  return view.runs;
}

export function getRunDetail(runId: string): Promise<RunDetail> {
  return invoke<RunDetail>('run_detail', { runId });
}

export function undoRun(runId: string): Promise<UndoReport> {
  return invoke<UndoReport>('undo', { runId });
}

export function purgeTrash(): Promise<PurgeReport> {
  return invoke<PurgeReport>('purge');
}
