import type { Category, ItemView, Risk } from '../../api/types.gen';

export interface ScanGroup {
  category: Category;
  items: ItemView[];
  bytes: number;
  estimate: boolean;
}

export function isLocked(item: ItemView): boolean {
  return !item.plannable;
}

/** Groups items by tool category, largest group first, largest item first. */
export function groupItems(items: ItemView[]): ScanGroup[] {
  const byCategory = new Map<Category, ItemView[]>();
  for (const item of items) {
    const list = byCategory.get(item.category) ?? [];
    list.push(item);
    byCategory.set(item.category, list);
  }
  const groups: ScanGroup[] = [];
  for (const [category, list] of byCategory) {
    const sorted = [...list].sort((a, b) => b.bytes_reclaimable - a.bytes_reclaimable);
    groups.push({
      category,
      items: sorted,
      bytes: sorted.reduce((sum, item) => sum + item.bytes_reclaimable, 0),
      estimate: sorted.some((item) => item.estimate),
    });
  }
  return groups.sort((a, b) => b.bytes - a.bytes || a.category.localeCompare(b.category));
}

export function riskTone(risk: Risk): string {
  switch (risk) {
    case 'regenerable':
      return 'risk-regenerable';
    case 'redownload':
      return 'risk-redownload';
    case 'user_data':
      return 'risk-user-data';
    case 'protected':
      return 'risk-protected';
  }
}
