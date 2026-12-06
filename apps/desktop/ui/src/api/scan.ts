import { invoke } from '@tauri-apps/api/core';
import type { ExplainView, ScanView } from './types.gen';

export function scan(): Promise<ScanView> {
  return invoke<ScanView>('scan');
}

export function explain(target: string): Promise<ExplainView> {
  return invoke<ExplainView>('explain', { target });
}
