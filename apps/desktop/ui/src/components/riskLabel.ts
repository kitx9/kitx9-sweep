import type { Risk } from '../api/types.gen';
import type { IconName } from './icons';

/** How one level of `Risk` is told to the user: words, icon and colour. */
export interface RiskLabelView {
  /** The i18n key of the one-line label. */
  key: string;
  icon: IconName;
  /** The `--kx-risk-*` colour, for the icon. */
  iconClass: string;
  /** Its soft fill, behind the pill form. */
  softClass: string;
}

const LABELS: Partial<Record<Risk, RiskLabelView>> = {
  regenerable: {
    key: 'riskLabel.regenerable',
    icon: 'refresh',
    iconClass: 'text-risk-regenerable',
    softClass: 'bg-risk-regenerable-soft',
  },
  redownload: {
    key: 'riskLabel.redownload',
    icon: 'cloud-download',
    iconClass: 'text-risk-redownload',
    softClass: 'bg-risk-redownload-soft',
  },
  user_data: {
    key: 'riskLabel.userData',
    icon: 'eye',
    iconClass: 'text-risk-user-data',
    softClass: 'bg-risk-user-data-soft',
  },
};

/**
 * The label for an item's risk, or `null` when there is none to show:
 * a protected item is never listed, so it has no "why it is safe" line.
 */
export function riskLabelFor(risk: Risk | null | undefined): RiskLabelView | null {
  return (risk && LABELS[risk]) || null;
}
