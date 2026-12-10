import type { Category } from '../../api/types.gen';
import type { IconName } from './icons';

/** The icon of each rule group, drawn in the same line style as the rest of the set. */
export const CATEGORY_ICON: Record<Category, IconName> = {
  xcode: 'hammer',
  node: 'package',
  rust: 'crate',
  go: 'speed',
  python: 'snake',
  java: 'jar',
  package_manager: 'layers',
  containers: 'containers',
  simulators: 'phone',
  browser: 'browser',
  app_cache: 'apps',
  system_cache: 'chip',
  logs: 'logs',
  temp: 'hourglass',
  project_build: 'folder-code',
  downloads: 'downloads',
  ai_assistant: 'assistant',
  large_old: 'archive',
  other: 'folder',
};

/** The icon of a rule group; a folder for one this app does not know yet. */
export function categoryIcon(category: Category | string): IconName {
  return CATEGORY_ICON[category as Category] ?? 'folder';
}
