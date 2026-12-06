import { invoke } from '@tauri-apps/api/core';
import type { Run } from './types.gen';

export function listRuns(): Promise<Run[]> {
  return invoke<Run[]>('runs');
}

export function undoRun(runId: string): Promise<void> {
  return invoke<void>('undo', { runId });
}

export function purgeTrash(): Promise<void> {
  return invoke<void>('purge');
}
