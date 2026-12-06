import { invoke } from '@tauri-apps/api/core';
import type { ApplyReport, Approval, PlanView } from './types.gen';

export type PlanStatus = 'pending' | 'approved' | 'expired' | 'applied';

export interface DesktopPlanView extends PlanView {
  status: PlanStatus;
  home_dir?: string | null;
}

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

export function applyPlan(hash: string): Promise<ApplyReport> {
  return invoke<ApplyReport>('apply', { hash });
}
