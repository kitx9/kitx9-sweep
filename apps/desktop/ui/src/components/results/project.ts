// Wording of project build folders: which project, which folder, how long ago.
import type { ConsumerItem } from '../../api/consumer';
import { t, tp } from '../../i18n';

const DAY_MS = 86_400_000;

export function isProjectBuild(item: ConsumerItem): boolean {
  return item.category === 'project_build';
}

/**
 * The project is the folder that holds the build folder: `~/code/app/target`
 * is the `target` folder of `app`.
 */
export function projectParts(path: string): { name: string; kind: string; folder: string } {
  const trimmed = path.replace(/[/\\]+$/, '');
  const cut = Math.max(trimmed.lastIndexOf('/'), trimmed.lastIndexOf('\\'));
  const folder = trimmed.slice(0, Math.max(cut, 0));
  const name = folder.split(/[/\\]/).pop() || folder;
  return { name, kind: trimmed.slice(cut + 1), folder };
}

/**
 * A project the scan left out because it was used too recently. The engine
 * unselects a plannable project folder for no other reason.
 */
export function isRecentProject(item: ConsumerItem): boolean {
  return isProjectBuild(item) && item.plannable && !item.selected;
}

function daysSince(timestampMs: number, nowMs: number): number {
  return Math.max(0, Math.floor((nowMs - timestampMs) / DAY_MS));
}

/** "Last used 41 days ago"; `null` when the scan did not record it. */
export function lastUsedText(item: ConsumerItem, nowMs: number = Date.now()): string | null {
  if (item.last_used_ms == null) return null;
  const days = daysSince(item.last_used_ms, nowMs);
  return days === 0 ? t('results.project.lastUsedToday') : tp('results.project.lastUsed', days);
}

/** Why a recent project starts unticked. */
export function recentText(item: ConsumerItem, nowMs: number = Date.now()): string {
  if (item.last_used_ms == null) return t('results.project.recentUnknown');
  const days = daysSince(item.last_used_ms, nowMs);
  return days === 0 ? t('results.project.recentToday') : tp('results.project.recent', days);
}
