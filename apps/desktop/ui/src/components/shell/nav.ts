import {
  History,
  House,
  ListChecks,
  ScanSearch,
  Settings,
  ShieldCheck,
  Stethoscope,
} from 'lucide-vue-next';
import type { Component } from 'vue';

export interface NavItem {
  /** Route name. */
  name: string;
  to: string;
  labelKey: string;
  icon: Component;
  /** Match the path exactly (Home is `/`, a prefix of every path). */
  exact?: boolean;
  /** Shows the count of plans waiting for approval. */
  pendingBadge?: boolean;
}

export interface NavGroup {
  key: string;
  labelKey: string;
  items: NavItem[];
}

export const NAV_GROUPS: NavGroup[] = [
  {
    key: 'overview',
    labelKey: 'app.navGroups.overview',
    items: [{ name: 'home', to: '/', labelKey: 'app.nav.home', icon: House, exact: true }],
  },
  {
    key: 'clean',
    labelKey: 'app.navGroups.clean',
    items: [
      { name: 'scan', to: '/scan', labelKey: 'app.nav.scan', icon: ScanSearch },
      { name: 'plan', to: '/plan', labelKey: 'app.nav.plan', icon: ListChecks },
      {
        name: 'approve',
        to: '/approve',
        labelKey: 'app.nav.approve',
        icon: ShieldCheck,
        pendingBadge: true,
      },
    ],
  },
  {
    key: 'history',
    labelKey: 'app.navGroups.history',
    items: [{ name: 'runs', to: '/runs', labelKey: 'app.nav.runs', icon: History }],
  },
  {
    key: 'system',
    labelKey: 'app.navGroups.system',
    items: [
      { name: 'doctor', to: '/doctor', labelKey: 'app.nav.doctor', icon: Stethoscope },
      { name: 'settings', to: '/settings', labelKey: 'app.nav.settings', icon: Settings },
    ],
  },
];
