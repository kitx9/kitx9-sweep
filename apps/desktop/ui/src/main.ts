import { createApp } from 'vue';
import './style.css';
import App from './App.vue';
import { initTheme } from './composables/useTheme';
import { initWindowLook } from './composables/useWindowLook';
import router from './router';

// Paint the theme and the OS look before the first frame so there is no flash;
// the backend confirms the look (and whether the window is translucent) a
// moment later.
initTheme();
void initWindowLook();
createApp(App).use(router).mount('#app');
