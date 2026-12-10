import { History, ListChecks, ScanSearch, ShieldCheck, Stethoscope } from 'lucide-vue-next';
import type { Component } from 'vue';
import type { ShellIconName } from './ShellIcon.vue';

export interface NavItem {
  /** Route name of the item's page. */
  name: string;
  to: string;
  labelKey: string;
  icon: ShellIconName;
  /** Route names of other pages that keep this item current: steps of a flow it starts. */
  alsoCurrent?: string[];
}

export interface NavGroup {
  /** Names the group in its heading. */
  labelKey: string;
  items: NavItem[];
}

/** A developer or agent page, linked from Settings > Developer tools. */
export interface AdvancedItem {
  name: string;
  to: string;
  labelKey: string;
  icon: Component;
}

/** The developer and agent pages, linked from Settings > Developer tools. */
export const ADVANCED_ITEMS: AdvancedItem[] = [
  { name: 'scan', to: '/advanced/scan', labelKey: 'app.nav.scan', icon: ScanSearch },
  { name: 'plan', to: '/advanced/plan', labelKey: 'app.nav.plan', icon: ListChecks },
  { name: 'approve', to: '/advanced/approve', labelKey: 'app.nav.approve', icon: ShieldCheck },
  { name: 'runs', to: '/advanced/runs', labelKey: 'app.nav.runs', icon: History },
  { name: 'doctor', to: '/advanced/doctor', labelKey: 'app.nav.doctor', icon: Stethoscope },
];

/** The sidebar: Smart Scan, History and Settings, and nothing else. */
export const NAV_GROUPS: NavGroup[] = [
  {
    labelKey: 'app.nav.groupClean',
    items: [
      // Smart Scan stays current through every step of a scan, Cleaned included.
      {
        name: 'smart-scan',
        to: '/',
        labelKey: 'app.nav.smartScan',
        icon: 'smart-scan',
        alsoCurrent: ['scanning', 'results', 'cleaned'],
      },
      { name: 'history', to: '/history', labelKey: 'app.nav.history', icon: 'history' },
    ],
  },
  {
    labelKey: 'app.nav.groupApp',
    items: [
      // The developer pages open from Settings, so Settings stays current there.
      {
        name: 'settings',
        to: '/settings',
        labelKey: 'app.nav.settings',
        icon: 'settings',
        alsoCurrent: ADVANCED_ITEMS.map((item) => item.name),
      },
    ],
  },
];
