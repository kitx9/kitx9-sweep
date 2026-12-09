import { open } from '@tauri-apps/plugin-dialog';

/** Asks for one folder with the system folder picker; `null` when cancelled. */
export async function pickFolder(): Promise<string | null> {
  const picked = await open({ directory: true, multiple: false });
  return typeof picked === 'string' ? picked : null;
}
