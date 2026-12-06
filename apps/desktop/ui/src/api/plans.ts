import { invoke } from '@tauri-apps/api/core';
import type {
  ApplyReport,
  Approval,
  PendingApproval,
  PlanStatusCode,
  PlanView,
} from './types.gen';

/** A stored plan's lifecycle status, as the engine decided it. */
export type PlanStatus = PlanStatusCode;

/**
 * What `apply` returns: the run report, or the `pending@1` document while the
 * plan waits for approval. Waiting is not an error.
 */
export type ApplyResult = ApplyReport | PendingApproval;

/** A stored plan: `plan-view` with the lifecycle status always present. */
export type DesktopPlanView = PlanView & { status: PlanStatus };

export function createPlan(itemIds: string[]): Promise<PlanView> {
  return invoke<PlanView>('create_plan', { itemIds });
}

export function listPlans(): Promise<DesktopPlanView[]> {
  return invoke<DesktopPlanView[]>('list_plans');
}

export function getPlan(hash: string): Promise<DesktopPlanView> {
  return invoke<DesktopPlanView>('get_plan', { hash });
}

export function approvePlan(hash: string, code: string): Promise<Approval> {
  return invoke<Approval>('approve', { hash, code });
}

export function applyPlan(hash: string): Promise<ApplyResult> {
  return invoke<ApplyResult>('apply', { hash });
}
