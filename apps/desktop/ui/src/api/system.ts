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
