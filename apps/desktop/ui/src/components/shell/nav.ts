import {
  History,
  ListChecks,
  ScanSearch,
  Settings,
  ShieldCheck,
  Sparkles,
  Stethoscope,
} from 'lucide-vue-next';
import type { Component } from 'vue';

export interface NavItem {
  /** Route name of the item's page. */
  name: string;
  to: string;
  labelKey: string;
  icon: Component;
  /** Route names of other pages that keep this item current: steps of a flow it starts. */
  alsoCurrent?: string[];
  /** Pinned to the bottom of the sidebar, above the footer. */
  bottom?: boolean;
}

/** The sidebar: Smart Scan, History and Settings, and nothing else. */
export const NAV_ITEMS: NavItem[] = [
  // Smart Scan stays current through Scanning and Results. Cleaned is the
  // newest entry of History, as in the design.
  {
    name: 'smart-scan',
    to: '/',
    labelKey: 'app.nav.smartScan',
    icon: Sparkles,
    alsoCurrent: ['scanning', 'results'],
  },
  { name: 'history', to: '/history', labelKey: 'app.nav.history', icon: History, alsoCurrent: ['cleaned'] },
  { name: 'settings', to: '/settings', labelKey: 'app.nav.settings', icon: Settings, bottom: true },
];

/** The developer and agent pages, linked from Settings > Developer tools. */
export const ADVANCED_ITEMS: NavItem[] = [
  { name: 'scan', to: '/advanced/scan', labelKey: 'app.nav.scan', icon: ScanSearch },
  { name: 'plan', to: '/advanced/plan', labelKey: 'app.nav.plan', icon: ListChecks },
  { name: 'approve', to: '/advanced/approve', labelKey: 'app.nav.approve', icon: ShieldCheck },
  { name: 'runs', to: '/advanced/runs', labelKey: 'app.nav.runs', icon: History },
  { name: 'doctor', to: '/advanced/doctor', labelKey: 'app.nav.doctor', icon: Stethoscope },
];
