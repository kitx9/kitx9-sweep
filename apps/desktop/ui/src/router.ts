import { createRouter, createWebHashHistory } from 'vue-router';
import ScanPage from './pages/ScanPage.vue';
import PlanPage from './pages/PlanPage.vue';
import ApprovePage from './pages/ApprovePage.vue';
import RunsPage from './pages/RunsPage.vue';

const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'scan', component: ScanPage },
    { path: '/plan', name: 'plan', component: PlanPage },
    { path: '/approve', name: 'approve', component: ApprovePage },
    { path: '/runs', name: 'runs', component: RunsPage },
  ],
});

export default router;
