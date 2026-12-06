import { invoke } from '@tauri-apps/api/core';
import type { Policy, PolicyGapView, PolicyStateView } from './types.gen';

// `PolicyStateView` and `PolicyGapView` are generated from the core schemas
// (`policy-status`, `pending`); the engine owns every rule about the policy.
export type PolicyStatus = PolicyStateView;
export type PolicyGapItem = PolicyGapView;

/** What the Settings page asks auto-approve to allow. Times are Unix milliseconds. */
export interface PolicySettings {
  enabled: boolean;
  allow_user_data: boolean;
  allow_native_commands: boolean;
  /** `null`: no size limit per run. */
  max_bytes: number | null;
  /** `null`: never expires. */
  expires_at: number | null;
}

/** A change computed but not made. `widens` means it needs the code. */
export interface PolicyProposal {
  policy: Policy;
  current: Policy | null;
  widens: boolean;
  /** The 4-character code to type to confirm this document. */
  code: string;
}

/** The key under which the backend counts wrong policy codes. */
export const POLICY_ATTEMPTS_KEY = 'policy';

export function getPolicy(): Promise<PolicyStatus> {
  return invoke<PolicyStatus>('get_policy');
}

export function proposePolicy(settings: PolicySettings): Promise<PolicyProposal> {
  return invoke<PolicyProposal>('propose_policy', { settings });
}

/** Stores the settings; `code` is only checked when the change turns auto-approve on or widens it. */
export function setPolicy(settings: PolicySettings, code: string): Promise<PolicyStatus> {
  return invoke<PolicyStatus>('set_policy', { settings, code });
}

export function turnOffPolicy(): Promise<PolicyStatus> {
  return invoke<PolicyStatus>('turn_off_policy');
}

/** Why auto-approve would not run this stored plan now; empty when it would, or when it is off. */
export function policyGaps(hash: string): Promise<PolicyGapItem[]> {
  return invoke<PolicyGapItem[]>('policy_gaps', { hash });
}
