// Contract for the consumer flow (Smart Scan -> Scanning -> Results -> Cleaned).
// The Tauri commands behind these wrappers live in
// apps/desktop/src-tauri/src/consumer.rs (ADR 0011); page code imports only from this module.
import { Channel, invoke } from '@tauri-apps/api/core';
import type {
  CleanResultView,
  CleanSkippedView,
  DiskSpaceView,
  ItemView,
  ScanGroupView,
  ScanProgress as ScanProgressView,
  ScanView,
} from './types.gen';

// These shapes are generated from the core schemas (`scan-progress`,
// `disk-space`, `clean-result`); the names below are the ones pages use.

/** One update per place checked: `done`/`total`, the localized plain-language
 * `current_label` (with `current_root` for a project folder), and `found_bytes`
 * so far (an estimate until the scan ends). The first update lists every
 * place in `places`. */
export type ScanProgress = ScanProgressView;

/** The volume that holds the home folder. */
export type DiskSpace = DiskSpaceView;

/** An item the clean left alone: `id`, plain `title`, localized `reason`. */
export type CleanSkipped = CleanSkippedView;

/** `moved_bytes` are pending in Trash until it is emptied; never "freed". */
export type CleanResult = CleanResultView;

/** A scan group (category) with its plain-language title and consequence. */
export type ScanGroup = ScanGroupView;

/** An item with its end-user wording; `title`/`consequence` come from the backend. */
export type ConsumerItem = ItemView & { title?: string; consequence?: string };

export function scanStream(onProgress: (p: ScanProgress) => void): Promise<ScanView> {
  const channel = new Channel<ScanProgress>();
  channel.onmessage = onProgress;
  return invoke<ScanView>('scan_stream', { onProgress: channel });
}

/** Stops the running scan. The stopped scan is not saved (its `scanStream`
 * fails with `cancelled`), so the previous scan stays the latest one. */
export function scanCancel(): Promise<void> {
  return invoke<void>('scan_cancel');
}

/** The saved latest scan (what a stopped scan left in place); `null` before the first scan. */
export function lastScan(): Promise<ScanView | null> {
  return invoke<ScanView | null>('last_scan');
}

export function diskSpace(): Promise<DiskSpace> {
  return invoke<DiskSpace>('disk_space');
}

/** One item of a running clean. `moved` is false for one that was skipped. */
export interface CleanProgress {
  done: number;
  total: number;
  item_id: string;
  moved: boolean;
}

export function cleanSelected(
  itemIds: string[],
  confirmedCheckFirst: boolean,
  onProgress: (progress: CleanProgress) => void = () => {},
): Promise<CleanResult> {
  const channel = new Channel<CleanProgress>();
  channel.onmessage = onProgress;
  return invoke<CleanResult>('clean_selected', { itemIds, confirmedCheckFirst, onProgress: channel });
}
