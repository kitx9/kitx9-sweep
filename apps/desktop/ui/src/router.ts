import { createRouter, createWebHashHistory, type RouteRecordRaw } from 'vue-router';
import ApprovePage from './pages/ApprovePage.vue';
import DoctorPage from './pages/DoctorPage.vue';
import HomePage from './pages/HomePage.vue';
import PlanPage from './pages/PlanPage.vue';
import RunsPage from './pages/RunsPage.vue';
import ScanPage from './pages/ScanPage.vue';
import SettingsPage from './pages/SettingsPage.vue';

declare module 'vue-router' {
  interface RouteMeta {
    /** i18n key of the page title shown in the header. */
    titleKey?: string;
    /** i18n key of the sidebar group the page belongs to. */
    groupKey?: string;
  }
}

export const routes: RouteRecordRaw[] = [
  {
    path: '/',
    name: 'home',
    component: HomePage,
    meta: { titleKey: 'app.nav.home', groupKey: 'app.navGroups.overview' },
  },
  {
    path: '/scan',
    name: 'scan',
    component: ScanPage,
    meta: { titleKey: 'app.nav.scan', groupKey: 'app.navGroups.clean' },
  },
  {
    path: '/plan',
    name: 'plan',
    component: PlanPage,
    meta: { titleKey: 'app.nav.plan', groupKey: 'app.navGroups.clean' },
  },
  {
    path: '/approve',
    name: 'approve',
    component: ApprovePage,
    meta: { titleKey: 'app.nav.approve', groupKey: 'app.navGroups.clean' },
  },
  {
    path: '/runs',
    name: 'runs',
    component: RunsPage,
    meta: { titleKey: 'app.nav.runs', groupKey: 'app.navGroups.history' },
  },
  {
    path: '/doctor',
    name: 'doctor',
    component: DoctorPage,
    meta: { titleKey: 'app.nav.doctor', groupKey: 'app.navGroups.system' },
  },
  {
    path: '/settings',
    name: 'settings',
    component: SettingsPage,
    meta: { titleKey: 'app.nav.settings', groupKey: 'app.navGroups.system' },
  },
];

const router = createRouter({
  history: createWebHashHistory(),
  routes,
});

export default router;
