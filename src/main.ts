import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import router from './router'
import './style.css'
import { useTheme } from './composables/useTheme'

// Initialize the theme before mounting so the first paint is correct.
useTheme()

createApp(App).use(createPinia()).use(router).mount('#app')
