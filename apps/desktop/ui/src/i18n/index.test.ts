import { describe, expect, it } from 'vitest';
import en from './en.json';
import { currentLang, pluralForm, t, tp } from './index';
import sharedEn from './shared/en.json';
import sharedVi from './shared/vi.json';
import vi from './vi.json';

function collectKeys(obj: Record<string, unknown>, prefix = ''): string[] {
  const keys: string[] = [];
  for (const [key, value] of Object.entries(obj)) {
    const full = prefix ? `${prefix}.${key}` : key;
    if (typeof value === 'object' && value !== null) {
      keys.push(...collectKeys(value as Record<string, unknown>, full));
    } else {
      keys.push(full);
    }
  }
  return keys.sort();
}

describe('i18n catalogs', () => {
  it('keeps en.json and vi.json keys identical', () => {
    expect(collectKeys(vi)).toEqual(collectKeys(en));
  });

  it('keeps shared en.json and vi.json keys identical', () => {
    expect(collectKeys(sharedVi)).toEqual(collectKeys(sharedEn));
  });

  it('does not duplicate generated shared keys in hand-edited desktop catalogs', () => {
    const desktopKeys = new Set(collectKeys(en));
    for (const sharedKey of collectKeys(sharedEn)) {
      expect(desktopKeys.has(sharedKey)).toBe(false);
    }
  });

  it('resolves generated shared risk, category, and status strings in en and vi', () => {
    currentLang.value = 'en';
    expect(t('risk.redownload')).toBe('Re-download');
    expect(t('category.app_cache')).toBe('App caches');
    expect(t('category.large_old')).toBe('Large and old files');
    expect(t('plan.status.pending')).toBe('Pending approval');
    expect(t('runs.status.completed')).toBe('Completed');

    currentLang.value = 'vi';
    expect(t('risk.redownload')).not.toBe('Re-download');
    expect(t('category.app_cache')).not.toBe('App caches');
    expect(t('plan.status.pending')).not.toBe('Pending approval');
    expect(t('runs.status.completed')).not.toBe('Completed');
    currentLang.value = 'en';
  });

  it('chooses plural forms in en and vi', () => {
    currentLang.value = 'en';
    expect(tp('approve.attemptsLeft', 1, { left: 1 })).toBe('1 attempt left');
    expect(tp('approve.attemptsLeft', 3, { left: 3 })).toBe('3 attempts left');
    expect(tp('approve.attemptsLeft', 0, { left: 0 })).toBe('0 attempts left');
    expect(tp('runs.summary.undoableHint', 1, { total: 1 })).toBe('of 1 run');
    expect(tp('doctor.summary.attention', 2)).toBe('2 checks need attention');
    expect(tp('scan.itemCount', 1)).toBe('1 item');
    currentLang.value = 'vi';
    expect(pluralForm(1)).toBe('other');
    expect(tp('approve.attemptsLeft', 1, { left: 1 })).toBe(tp('approve.attemptsLeft', 3, { left: 1 }));
    currentLang.value = 'en';
  });

  it('keeps every plural pair complete and free of (s) in both languages', () => {
    for (const catalog of [en, vi]) {
      const keys = collectKeys(catalog);
      for (const key of keys) {
        if (key.endsWith('_one')) {
          expect(keys).toContain(`${key.slice(0, -4)}_other`);
        }
      }
      expect(JSON.stringify(catalog)).not.toMatch(/\(e?s\)/);
    }
  });
});
