<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { RouterView, useRoute, useRouter } from 'vue-router'
import { BookOpen, Disc3, FolderDown, ScrollText, Settings } from 'lucide-vue-next'
import MiniPlayer from '@/components/player/MiniPlayer.vue'
import PlaybackPersistence from '@/components/player/PlaybackPersistence.vue'
import UpdateDialog from '@/components/common/UpdateDialog.vue'
import { usePlayerStore } from '@/stores/player'
import { useUpdateStore } from '@/stores/update'
import { isNativePlayerAvailable } from '@/lib/nativePlayer'
import { loadSpots } from '@/lib/spots'
import { flush, logger } from '@/lib/logger'
import { loadReadingSettings } from '@/composables/useSettings'

const route = useRoute()
const router = useRouter()
const update = useUpdateStore()

onMounted(async () => {
  await loadSpots()
  const player = usePlayerStore()
  // Reading settings (incl. the default speed) must be in place before a
  // playback session starts.
  await loadReadingSettings()
  player.restoreSpeed()
  // The native bridge is injected by MainActivity shortly after start;
  // poll briefly until it appears, then switch playback to the native backend.
  let attempts = 0
  const timer = window.setInterval(() => {
    attempts += 1
    if (isNativePlayerAvailable()) {
      logger.notice('lips::native', 'native playback bridge available', { attempts })
      player.setNativeMode(true)
      window.clearInterval(timer)
    } else if (attempts >= 60) {
      logger.info('lips::native', 'no native bridge found, using web audio')
      window.clearInterval(timer)
    }
  }, 200)

  // Coming back from the background: flush what was logged while paused.
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') void flush()
  })

  // Silent update check at most once per 24 h (and only when online).
  void update.checkOnStartup()
})

const navItems = [
  { name: 'library', label: 'Library', to: '/', icon: BookOpen },
  { name: 'player', label: 'Player', to: '/player', icon: Disc3 },
  { name: 'engines', label: 'Engines', to: '/engines', icon: FolderDown },
  { name: 'logs', label: 'Logs', to: '/logs', icon: ScrollText },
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

// Press the wordmark five times for the keyboard shortcut hint.
const logoTaps = ref(0)
const hintOpen = ref(false)
function tapLogo() {
  logoTaps.value += 1
  if (logoTaps.value >= 5) {
    hintOpen.value = !hintOpen.value
    logoTaps.value = 0
  }
}
</script>

<template>
  <div class="flex h-full min-h-0 bg-bg text-text">
    <!-- Desktop sidebar -->
    <aside
      class="hidden md:flex md:w-60 md:flex-col md:shrink-0 border-r border-border bg-surface px-3 pb-5"
      style="padding-top: calc(env(safe-area-inset-top, 0px) + 1.25rem)"
    >
      <button class="mb-8 flex items-center gap-3 rounded-2xl px-3 py-2 text-left press" @click="tapLogo(); router.push('/')">
        <div class="flex h-10 w-10 items-center justify-center rounded-xl bg-marmalade text-accent-contrast">
          <BookOpen :size="20" :stroke-width="2.2" />
        </div>
        <div>
          <div class="font-display text-xl font-semibold leading-none">Lips</div>
          <div class="mt-1 text-[11px] uppercase tracking-[0.14em] text-text-muted">Audiobook maker</div>
        </div>
      </button>

      <nav class="flex flex-col gap-1">
        <RouterLink
          v-for="item in navItems"
          :key="item.name"
          :to="item.to"
          class="press flex items-center gap-3 rounded-2xl px-3 py-2.5 text-sm font-medium"
          :class="
            isActive(item.name)
              ? 'bg-marmalade/15 text-marmalade-700 dark:text-marmalade-300'
              : 'text-text-muted hover:bg-surface-2 hover:text-text'
          "
        >
          <component :is="item.icon" :size="19" :stroke-width="isActive(item.name) ? 2.3 : 1.8" />
          {{ item.label }}
        </RouterLink>
      </nav>

      <div v-if="hintOpen" class="mt-6 rounded-2xl border border-border bg-surface-2 p-3 text-xs text-text-muted">
        <div class="mb-1 font-semibold text-text">Shortcuts</div>
        <div class="flex justify-between py-0.5"><span>Add novel</span><kbd>Library</kbd></div>
        <div class="flex justify-between py-0.5"><span>Play / pause</span><kbd>Space</kbd></div>
        <div class="flex justify-between py-0.5"><span>Next paragraph</span><kbd>→</kbd></div>
      </div>

      <div class="mt-auto px-3 pt-6 text-[11px] leading-relaxed text-text-muted">
        v0.1.6<br />The files stay on your phone.
      </div>
    </aside>

    <!-- Content -->
    <main class="safe-top flex-1 min-w-0 min-h-0 overflow-y-auto pb-40 md:pb-20">
      <RouterView />
    </main>

    <!-- Bottom bar: mini player (above) + mobile nav, on every screen size -->
    <div class="fixed inset-x-0 bottom-0 z-30 md:left-60">
      <PlaybackPersistence v-if="!isSetup" />
      <MiniPlayer v-if="!isSetup" />
      <nav
        v-if="!isSetup"
        class="flex items-stretch justify-around border-t border-border bg-surface md:hidden"
        style="padding-bottom: env(safe-area-inset-bottom, 0px)"
      >
        <RouterLink
          v-for="item in navItems"
          :key="item.name"
          :to="item.to"
          class="flex flex-1 flex-col items-center gap-0.5 py-2.5 text-[11px] font-medium"
          :class="isActive(item.name) ? 'text-marmalade-600 dark:text-marmalade-400' : 'text-text-muted'"
        >
          <span
            class="flex h-7 w-12 items-center justify-center rounded-full transition-colors"
            :class="isActive(item.name) ? 'bg-marmalade/20' : ''"
          >
            <component :is="item.icon" :size="19" :stroke-width="isActive(item.name) ? 2.3 : 1.8" />
          </span>
          {{ item.label }}
        </RouterLink>
      </nav>
    </div>
  </div>

  <UpdateDialog />
</template>

<style scoped>
kbd {
  border-radius: 0.375rem;
  border: 1px solid var(--border-strong);
  background: var(--surface);
  padding: 0 0.35rem;
  font-family: var(--font-mono);
  font-size: 0.6875rem;
  line-height: 1.5;
  color: var(--text);
}
</style>
