import { mount } from '@vue/test-utils';
import { CloudDownload, Eye, RefreshCw } from 'lucide-vue-next';
import { beforeEach, describe, expect, it } from 'vitest';
import { currentLang, t } from '../i18n';
import RiskLabel from './RiskLabel.vue';
import { riskLabelFor } from './riskLabel';

beforeEach(() => {
  currentLang.value = 'en';
});

describe('riskLabelFor', () => {
  it('maps each risk to its words, icon and --kx-risk-* tone', () => {
    expect(riskLabelFor('regenerable')).toMatchObject({
      key: 'riskLabel.regenerable',
      icon: RefreshCw,
      tone: 'risk-regenerable',
    });
    expect(riskLabelFor('redownload')).toMatchObject({
      key: 'riskLabel.redownload',
      icon: CloudDownload,
      tone: 'risk-redownload',
    });
    expect(riskLabelFor('user_data')).toMatchObject({
      key: 'riskLabel.userData',
      icon: Eye,
      tone: 'risk-user-data',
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
  it('shows a pill with an icon in the Details pane form', () => {
    const w = mount(RiskLabel, { props: { risk: 'redownload' } });
    const label = w.get('[data-part="risk-label"]');
    expect(label.text()).toBe('Downloads again when needed');
    expect(label.attributes('data-tone')).toBe('risk-redownload');
    expect(label.find('svg').exists()).toBe(true);
  });

  it('shows compact text with an icon for a list row', () => {
    const w = mount(RiskLabel, { props: { risk: 'regenerable', variant: 'inline' } });
    const label = w.get('[data-part="risk-label"]');
    expect(label.text()).toBe('Rebuilds itself');
    expect(label.classes()).toContain('text-risk-regenerable');
    expect(label.attributes('data-tone')).toBeUndefined();
    expect(label.find('svg').exists()).toBe(true);
  });

  it('renders nothing for a protected item', () => {
    const w = mount(RiskLabel, { props: { risk: 'protected' } });
    expect(w.find('[data-part="risk-label"]').exists()).toBe(false);
  });
});
