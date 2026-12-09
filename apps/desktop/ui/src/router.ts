import { createRouter, createWebHashHistory, type RouteRecordRaw } from 'vue-router';
import CleanedView from './components/cleaned/CleanedView.vue';
import HistoryView from './components/history/HistoryView.vue';
import ScanningView from './components/scanning/ScanningView.vue';
import SmartScanView from './components/smartscan/SmartScanView.vue';
import ApprovePage from './pages/ApprovePage.vue';
import DoctorPage from './pages/DoctorPage.vue';
import PlanPage from './pages/PlanPage.vue';
import ResultsPage from './pages/ResultsPage.vue';
import RunsPage from './pages/RunsPage.vue';
import ScanPage from './pages/ScanPage.vue';
import SettingsPage from './pages/SettingsPage.vue';

declare module 'vue-router' {
  interface RouteMeta {
    /** i18n key of the page title shown in the header. */
    titleKey?: string;
  }
}

export const routes: RouteRecordRaw[] = [
  {
    path: '/',
    name: 'smart-scan',
    component: SmartScanView,
    meta: { titleKey: 'app.nav.smartScan' },
  },
  // The steps of a scan; they have no entry of their own in the sidebar, and
  // the toolbar keeps the Smart Scan title while each step has its own heading.
  {
    path: '/scanning',
    name: 'scanning',
    component: ScanningView,
    meta: { titleKey: 'app.nav.smartScan' },
  },
  {
    path: '/results',
    name: 'results',
    component: ResultsPage,
    meta: { titleKey: 'app.nav.smartScan' },
  },
  {
    path: '/cleaned',
    name: 'cleaned',
    component: CleanedView,
    meta: { titleKey: 'app.nav.smartScan' },
  },
  {
    path: '/history',
    name: 'history',
    component: HistoryView,
    meta: { titleKey: 'app.nav.history' },
  },
  {
    path: '/settings',
    name: 'settings',
    component: SettingsPage,
    meta: { titleKey: 'app.nav.settings' },
  },
  // The developer and agent pages, linked from Settings > Developer tools.
  {
    path: '/advanced/scan',
    name: 'scan',
    component: ScanPage,
    meta: { titleKey: 'app.nav.scan' },
  },
  {
    path: '/advanced/plan',
    name: 'plan',
    component: PlanPage,
    meta: { titleKey: 'app.nav.plan' },
  },
  {
    path: '/advanced/approve',
    name: 'approve',
    component: ApprovePage,
    meta: { titleKey: 'app.nav.approve' },
  },
  {
    path: '/advanced/runs',
    name: 'runs',
    component: RunsPage,
    meta: { titleKey: 'app.nav.runs' },
  },
  {
    path: '/advanced/doctor',
    name: 'doctor',
    component: DoctorPage,
    meta: { titleKey: 'app.nav.doctor' },
  },
];

const router = createRouter({
  history: createWebHashHistory(),
  routes,
});

export default router;
