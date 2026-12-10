import { invoke } from '@tauri-apps/api/core';
import type { DoctorView, OverviewView } from './types.gen';

// The doctor and overview documents are generated from the core schemas
// (`doctor`, `overview`); every number in them comes from the engine.
export type Doctor = DoctorView;
export type Overview = OverviewView;

export function getDoctor(): Promise<Doctor> {
  return invoke<Doctor>('doctor');
}

export function getOverview(): Promise<Overview> {
  return invoke<Overview>('overview');
}

/** What the Full Disk Access probe found. `not_applicable` off macOS. */
export type FullDiskAccessState = 'granted' | 'denied' | 'unknown' | 'not_applicable';

export function getFullDiskAccess(): Promise<FullDiskAccessState> {
  return invoke<FullDiskAccessState>('full_disk_access');
}

/** Opens the Full Disk Access pane of System Settings (macOS only). */
export function openFullDiskAccessSettings(): Promise<void> {
  return invoke<void>('open_full_disk_access_settings');
}
