import { createApp } from 'vue';
import './style.css';
import App from './App.vue';
import { initTheme } from './composables/useTheme';
import router from './router';

// Paint the theme before the first frame so there is no flash.
initTheme();
createApp(App).use(router).mount('#app');
