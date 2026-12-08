import { createRouter, createWebHashHistory, type RouteRecordRaw } from 'vue-router';
import ApprovePage from './pages/ApprovePage.vue';
import CleanedPage from './pages/CleanedPage.vue';
import DoctorPage from './pages/DoctorPage.vue';
import HistoryPage from './pages/HistoryPage.vue';
import PlanPage from './pages/PlanPage.vue';
import ResultsPage from './pages/ResultsPage.vue';
import RunsPage from './pages/RunsPage.vue';
import ScanPage from './pages/ScanPage.vue';
import ScanningPage from './pages/ScanningPage.vue';
import SettingsPage from './pages/SettingsPage.vue';
import SmartScanPage from './pages/SmartScanPage.vue';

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
    component: SmartScanPage,
    meta: { titleKey: 'app.nav.smartScan' },
  },
  // The steps of a scan; they have no entry of their own in the sidebar.
  {
    path: '/scanning',
    name: 'scanning',
    component: ScanningPage,
    meta: { titleKey: 'scanning.title' },
  },
  {
    path: '/results',
    name: 'results',
    component: ResultsPage,
    meta: { titleKey: 'results.title' },
  },
  {
    path: '/cleaned',
    name: 'cleaned',
    component: CleanedPage,
    meta: { titleKey: 'cleaned.title' },
  },
  {
    path: '/history',
    name: 'history',
    component: HistoryPage,
    meta: { titleKey: 'app.nav.history' },
  },
  {
    path: '/settings',
    name: 'settings',
    component: SettingsPage,
    meta: { titleKey: 'app.nav.settings' },
  },
  // The developer and agent pages, linked from Settings > Advanced.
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
