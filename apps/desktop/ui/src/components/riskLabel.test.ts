import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it } from 'vitest';
import { currentLang, t } from '../i18n';
import RiskLabel from './RiskLabel.vue';
import { riskLabelFor } from './riskLabel';

beforeEach(() => {
  currentLang.value = 'en';
});

describe('riskLabelFor', () => {
  it('maps each risk to its words, icon and --kx-risk-* colour', () => {
    expect(riskLabelFor('regenerable')).toMatchObject({
      key: 'riskLabel.regenerable',
      icon: 'refresh',
      iconClass: 'text-risk-regenerable',
    });
    expect(riskLabelFor('redownload')).toMatchObject({
      key: 'riskLabel.redownload',
      icon: 'cloud-download',
      iconClass: 'text-risk-redownload',
    });
    expect(riskLabelFor('user_data')).toMatchObject({
      key: 'riskLabel.userData',
      icon: 'eye',
      iconClass: 'text-risk-user-data',
    });
  });

  it('has no label for a protected item or no risk', () => {
    expect(riskLabelFor('protected')).toBeNull();
    expect(riskLabelFor(null)).toBeNull();
    expect(riskLabelFor(undefined)).toBeNull();
  });

  it('says it in plain English and Vietnamese', () => {
    expect(t('riskLabel.regenerable')).toBe('Rebuilds itself');
    expect(t('riskLabel.redownload')).toBe('Downloads again when needed');
    expect(t('riskLabel.userData')).toBe('Check first');
    currentLang.value = 'vi';
    for (const key of ['regenerable', 'redownload', 'userData']) {
      expect(t(`riskLabel.${key}`)).not.toBe(`riskLabel.${key}`);
    }
    expect(t('riskLabel.regenerable')).not.toBe('Rebuilds itself');
  });
});

describe('RiskLabel', () => {
  it('shows a pill with neutral words and a coloured icon in the Details pane form', () => {
    const w = mount(RiskLabel, { props: { risk: 'redownload' } });
    const label = w.get('[data-part="risk-label"]');
    expect(label.text()).toBe('Downloads again when needed');
    expect(label.classes()).toEqual(expect.arrayContaining(['bg-risk-redownload-soft', 'text-text']));
    expect(label.get('[data-part="risk-icon"]').classes()).toContain('text-risk-redownload');
    expect(label.find('svg').exists()).toBe(true);
  });

  it('shows muted words with a coloured icon on a list row', () => {
    const w = mount(RiskLabel, { props: { risk: 'regenerable', variant: 'inline' } });
    const label = w.get('[data-part="risk-label"]');
    expect(label.text()).toBe('Rebuilds itself');
    expect(label.classes()).toContain('text-muted');
    expect(label.get('[data-part="risk-icon"]').classes()).toContain('text-risk-regenerable');
    expect(label.find('svg').exists()).toBe(true);
  });

  it('takes the colour of a selected row', () => {
    const w = mount(RiskLabel, { props: { risk: 'regenerable', variant: 'inline', selected: true } });
    expect(w.get('[data-part="risk-label"]').classes()).toContain('text-accent-fg');
    expect(w.get('[data-part="risk-icon"]').classes()).not.toContain('text-risk-regenerable');
  });

  it('renders nothing for a protected item', () => {
    const w = mount(RiskLabel, { props: { risk: 'protected' } });
    expect(w.find('[data-part="risk-label"]').exists()).toBe(false);
  });
});
