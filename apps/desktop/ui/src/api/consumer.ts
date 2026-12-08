// Contract for the consumer flow (Smart Scan -> Scanning -> Results -> Cleaned).
// The Tauri commands behind these wrappers are added by the backend change of
// the consumer UI wave; page code imports only from this module.
import { Channel, invoke } from '@tauri-apps/api/core';
import type { ItemView, ScanView } from './types.gen';

export interface ScanProgress {
  done: number;
  total: number;
  /** Localized, plain-language name of the place being checked. */
  current_label: string;
  found_bytes: number;
}

export interface DiskSpace {
  total_bytes: number;
  free_bytes: number;
  mount: string;
}

export interface CleanSkipped {
  id: string;
  title: string;
  reason: string;
}

export interface CleanResult {
  run_id: string;
  /** Bytes moved to Trash; pending until Trash is emptied. */
  moved_bytes: number;
  item_count: number;
  skipped: CleanSkipped[];
  free_before: number;
  free_after: number;
}

/** An item with its end-user wording; `title`/`consequence` come from the backend. */
export type ConsumerItem = ItemView & { title?: string; consequence?: string };

export function scanStream(onProgress: (p: ScanProgress) => void): Promise<ScanView> {
  const channel = new Channel<ScanProgress>();
  channel.onmessage = onProgress;
  return invoke<ScanView>('scan_stream', { onProgress: channel });
}

export function diskSpace(): Promise<DiskSpace> {
  return invoke<DiskSpace>('disk_space');
}

export function cleanSelected(itemIds: string[], confirmedCheckFirst: boolean): Promise<CleanResult> {
  return invoke<CleanResult>('clean_selected', { itemIds, confirmedCheckFirst });
}
