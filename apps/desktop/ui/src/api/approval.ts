import { invoke } from '@tauri-apps/api/core';

/** Wrong-code budget of a plan; the counter lives in the backend. */
export interface ApprovalStatus {
  attempts_left: number;
  locked: boolean;
}

export function approvalStatus(hash: string): Promise<ApprovalStatus> {
  return invoke<ApprovalStatus>('approval_status', { hash });
}
