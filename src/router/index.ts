import { createRouter, createWebHashHistory, type RouteRecordRaw } from 'vue-router'
import { call, isTauri } from '@/lib/tauri'
import type { SetupState } from '@/lib/types'

const routes: RouteRecordRaw[] = [
  {
    path: '/',
    name: 'library',
    component: () => import('@/views/LibraryView.vue'),
    meta: { title: 'Library', nav: true },
  },
  {
    path: '/book/:id',
    name: 'book',
    component: () => import('@/views/BookView.vue'),
    meta: { title: 'Book' },
  },
  {
    path: '/chapter/:id',
    name: 'chapter',
    component: () => import('@/views/ChapterView.vue'),
    meta: { title: 'Chapter' },
  },
  {
    path: '/player',
    name: 'player',
    component: () => import('@/views/PlayerView.vue'),
    meta: { title: 'Player', nav: true },
  },
  {
    path: '/setup',
    name: 'setup',
    component: () => import('@/views/SetupView.vue'),
    meta: { title: 'Setup' },
  },
  {
    path: '/engines',
    name: 'engines',
    component: () => import('@/views/EnginesView.vue'),
    meta: { title: 'Engines', nav: true },
  },
  {
    path: '/models',
    redirect: '/engines',
  },
  {
    path: '/settings',
    name: 'settings',
    component: () => import('@/views/SettingsView.vue'),
    meta: { title: 'Settings', nav: true },
  },
]

const router = createRouter({
  history: createWebHashHistory(),
  routes,
})

router.afterEach((to) => {
  const title = (to.meta.title as string | undefined) ?? 'Lips'
  document.title = `${title} · Lips`
})

// First-run redirect: no engine installed and setup not finished -> /setup.
router.beforeEach(async (to) => {
  if (!isTauri()) return true
  if (to.name === 'setup') return true
  try {
    const state = await call<SetupState>('get_setup_state')
    if (!state.setupDone && !state.hasEngine) {
      return { name: 'setup' }
    }
  } catch {
    /* if the backend is not ready yet, let navigation continue */
  }
  return true
})

export default router
