// "Show in Finder / Explorer / folder". The Tauri commands behind these
// wrappers live in apps/desktop/src-tauri/src/reveal.rs: they answer only for
// paths the app itself reported (a scanned item, or an entry of `runId`).
import { invoke } from '@tauri-apps/api/core';

/** Whether a path the app reported is still on disk. */
export function pathExists(path: string, runId?: string): Promise<boolean> {
  return invoke<boolean>('path_exists', { path, runId: runId ?? null });
}

/** Shows a path the app reported in the system file manager. */
export function revealPath(path: string, runId?: string): Promise<void> {
  return invoke<void>('reveal_path', { path, runId: runId ?? null });
}
