import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import router from './router'
import './style.css'
import { useTheme } from './composables/useTheme'
import { logger, flush } from './lib/logger'

// Global error capture: every uncaught error/rejection is logged, never dropped.
window.addEventListener('error', (event) => {
  logger.error('lips::window', `uncaught error: ${event.message}`, {
    file: event.filename,
    line: event.lineno,
    column: event.colno,
    error: event.error instanceof Error ? `${event.error.name}: ${event.error.message}` : String(event.error ?? ''),
  })
})

window.addEventListener('unhandledrejection', (event) => {
  const reason = event.reason
  logger.error('lips::window', 'unhandled promise rejection', {
    error: reason instanceof Error ? `${reason.name}: ${reason.message}` : String(reason),
  })
})

// Flush queued logs when the page is hidden/closed so the tail is not lost.
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden') void flush()
})
window.addEventListener('pagehide', () => {
  void flush()
})
window.addEventListener('beforeunload', () => {
  void flush()
})

// Track the visible viewport (keyboard included) so bottom sheets stay above
// the on-screen keyboard instead of hiding their buttons under it.
function trackViewportHeight() {
  const apply = () => {
    const height = window.visualViewport?.height ?? window.innerHeight
    document.documentElement.style.setProperty('--app-height', `${Math.round(height)}px`)
  }
  apply()
  window.visualViewport?.addEventListener('resize', apply)
  window.visualViewport?.addEventListener('scroll', apply)
  window.addEventListener('resize', apply)
}
trackViewportHeight()

// Initialize the theme before mounting so the first paint is correct.
useTheme()

const app = createApp(App)
app.config.errorHandler = (err, _instance, info) => {
  logger.error('lips::vue', `unhandled component error (${info})`, {
    error: err instanceof Error ? `${err.name}: ${err.message}` : String(err),
    component: info,
  })
  console.error(err)
}

logger.notice('lips::startup', 'frontend booting', {
  userAgent: navigator.userAgent,
  language: navigator.language,
  theme: window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
})

app.use(createPinia()).use(router)
app.mount('#app')
