import { CloudDownload, Eye, RefreshCw } from 'lucide-vue-next';
import type { Component } from 'vue';
import type { Risk } from '../api/types.gen';
import type { BadgeTone } from './ui/types';

/** How one level of `Risk` is told to the user: words, icon and colour. */
export interface RiskLabelView {
  /** The i18n key of the one-line label. */
  key: string;
  icon: Component;
  /** A `--kx-risk-*` tone. */
  tone: BadgeTone;
  /** Text colour class of the compact (inline) form. */
  textClass: string;
}

const LABELS: Partial<Record<Risk, RiskLabelView>> = {
  regenerable: {
    key: 'riskLabel.regenerable',
    icon: RefreshCw,
    tone: 'risk-regenerable',
    textClass: 'text-risk-regenerable',
  },
  redownload: {
    key: 'riskLabel.redownload',
    icon: CloudDownload,
    tone: 'risk-redownload',
    textClass: 'text-risk-redownload',
  },
  user_data: {
    key: 'riskLabel.userData',
    icon: Eye,
    tone: 'risk-user-data',
    textClass: 'text-risk-user-data',
  },
};

/**
 * The label for an item's risk, or `null` when there is none to show:
 * a protected item is never listed, so it has no "why it is safe" line.
 */
export function riskLabelFor(risk: Risk | null | undefined): RiskLabelView | null {
  return (risk && LABELS[risk]) || null;
}
