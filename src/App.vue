<script setup lang="ts">
import { computed } from 'vue'
import { RouterView, useRoute, useRouter } from 'vue-router'
import { BookOpen, Disc3, FolderDown, Settings } from 'lucide-vue-next'
import MiniPlayer from '@/components/player/MiniPlayer.vue'

const route = useRoute()
const router = useRouter()

const navItems = [
  { name: 'library', label: 'Library', to: '/', icon: BookOpen },
  { name: 'player', label: 'Player', to: '/player', icon: Disc3 },
  { name: 'models', label: 'Models', to: '/models', icon: FolderDown },
  { name: 'settings', label: 'Settings', to: '/settings', icon: Settings },
]

const activeName = computed(() => {
  // Book/Chapter pages belong to the Library tab.
  if (route.name === 'book' || route.name === 'chapter') return 'library'
  return String(route.name ?? 'library')
})

const isSetup = computed(() => route.name === 'setup')

function isActive(name: string) {
  return activeName.value === name
}
</script>

<template>
  <div class="flex h-full min-h-0 bg-bg text-text">
    <!-- Desktop sidebar -->
    <aside
      class="hidden md:flex md:w-60 md:flex-col md:shrink-0 border-r border-border bg-surface px-3 py-5"
    >
      <button
        class="mb-8 flex items-center gap-3 rounded-2xl px-3 py-2 text-left"
        @click="router.push('/')"
      >
        <div
          class="flex h-10 w-10 items-center justify-center rounded-xl bg-marmalade text-[#241500]"
        >
          <BookOpen :size="20" />
        </div>
        <div>
          <div class="text-lg font-bold tracking-tight leading-none">Lips</div>
          <div class="mt-0.5 text-xs text-text-muted">Audiobook studio</div>
        </div>
      </button>

      <nav class="flex flex-col gap-1">
        <RouterLink
          v-for="item in navItems"
          :key="item.name"
          :to="item.to"
          class="flex items-center gap-3 rounded-2xl px-3 py-2.5 text-sm font-medium transition-colors"
          :class="
            isActive(item.name)
              ? 'bg-marmalade/15 text-marmalade-700 dark:text-marmalade-300'
              : 'text-text-muted hover:bg-surface-2 hover:text-text'
          "
        >
          <component :is="item.icon" :size="20" :stroke-width="isActive(item.name) ? 2.4 : 2" />
          {{ item.label }}
        </RouterLink>
      </nav>

      <div class="mt-auto px-3 pt-6 text-xs text-text-muted">v0.1.0 · local &amp; offline</div>
    </aside>

    <!-- Content -->
    <main class="flex-1 min-w-0 min-h-0 overflow-y-auto pb-40 md:pb-20">
      <RouterView />
    </main>

    <!-- Bottom bar: mini player (above) + mobile nav, on every screen size -->
    <div
      class="fixed inset-x-0 bottom-0 z-30 md:left-60"
      style="padding-bottom: env(safe-area-inset-bottom)"
    >
      <MiniPlayer v-if="!isSetup" />
      <nav
        v-if="!isSetup"
        class="flex items-stretch justify-around border-t border-border bg-surface/95 backdrop-blur md:hidden"
      >
        <RouterLink
          v-for="item in navItems"
          :key="item.name"
          :to="item.to"
          class="flex flex-1 flex-col items-center gap-0.5 py-2.5 text-[11px] font-medium transition-colors"
          :class="isActive(item.name) ? 'text-marmalade-600 dark:text-marmalade-400' : 'text-text-muted'"
        >
          <span
            class="flex h-7 w-12 items-center justify-center rounded-full transition-colors"
            :class="isActive(item.name) ? 'bg-marmalade/20' : ''"
          >
            <component :is="item.icon" :size="20" :stroke-width="isActive(item.name) ? 2.4 : 2" />
          </span>
          {{ item.label }}
        </RouterLink>
      </nav>
    </div>
  </div>
</template>
