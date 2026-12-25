import { createRouter, createWebHashHistory, type RouteRecordRaw } from 'vue-router'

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
    path: '/models',
    name: 'models',
    component: () => import('@/views/ModelsView.vue'),
    meta: { title: 'Models', nav: true },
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

export default router
