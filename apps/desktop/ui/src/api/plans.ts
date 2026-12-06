import { invoke } from '@tauri-apps/api/core';
import type { ApplyReport, Approval, PlanView } from './types.gen';

export function createPlan(itemIds: string[]): Promise<PlanView> {
  return invoke<PlanView>('create_plan', { itemIds });
}

export function listPlans(): Promise<PlanView[]> {
  return invoke<PlanView[]>('list_plans');
}

export function getPlan(hash: string): Promise<PlanView> {
  return invoke<PlanView>('get_plan', { hash });
}

export function approvePlan(hash: string, code: string): Promise<Approval> {
  return invoke<Approval>('approve', { hash, code });
}

export function applyPlan(hash: string): Promise<ApplyReport> {
  return invoke<ApplyReport>('apply', { hash });
}
