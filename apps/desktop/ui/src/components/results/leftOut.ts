// Why an item is left out of the clean, in end-user words. The engine decides
// (`selected`, `plannable`, `exclusion.code`); this only words its answer. The
// engine's exclusion messages are written for developers, so they are not shown.
import type { ConsumerItem } from '../../api/consumer';
import { t } from '../../i18n';
import { isProjectBuild, recentText } from './project';

/** `locked`: cannot be ticked. `recent`: changed too lately. `checkFirst`: may be the user's own data. */
export type LeftOutKind = 'locked' | 'recent' | 'checkFirst';

export interface LeftOut {
  kind: LeftOutKind;
  text: string;
}

/** "In use by Xcode"; without names when the holder is unknown. */
function inUseText(item: ConsumerItem): string {
  const apps = [...new Set(item.held_by.map((holder) => holder.name))].filter((name) => name !== 'unknown');
  return apps.length > 0
    ? t('results.leftOut.inUseBy', { apps: apps.join(', ') })
    : t('results.leftOut.inUse');
}

function refusal(item: ConsumerItem, nowMs: number): LeftOut {
  switch (item.exclusion?.code) {
    case 'min_age':
      return {
        kind: 'recent',
        text: isProjectBuild(item) ? recentText(item, nowMs) : t('results.leftOut.recent'),
      };
    case 'held':
      return { kind: 'locked', text: inUseText(item) };
    case 'protected':
    case 'protected_risk':
      return { kind: 'locked', text: t('results.leftOut.protected') };
    case 'contains_protected':
      return { kind: 'locked', text: t('results.leftOut.containsProtected') };
    case 'contains_others':
      return { kind: 'locked', text: t('results.leftOut.containsOthers') };
    default:
      return { kind: 'locked', text: t('results.list.locked') };
  }
}

/**
 * The reason to show beside an item that is not in the clean; `null` when it is
 * included, or when only the user's own untick keeps it out.
 */
export function leftOutReason(
  item: ConsumerItem,
  included: boolean,
  nowMs: number = Date.now(),
): LeftOut | null {
  if (!item.plannable) return refusal(item, nowMs);
  if (item.needs_terminal) return { kind: 'locked', text: t('results.list.needsTerminal') };
  if (included) return null;
  if (item.risk === 'user_data') return { kind: 'checkFirst', text: t('results.leftOut.checkFirst') };
  if (item.selected) return null;
  if (item.held_by.length > 0) return { kind: 'locked', text: inUseText(item) };
  if (isProjectBuild(item)) return { kind: 'recent', text: recentText(item, nowMs) };
  return { kind: 'recent', text: t('results.leftOut.notPicked') };
}
