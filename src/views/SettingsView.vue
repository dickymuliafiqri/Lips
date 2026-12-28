<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import {
  Bell,
  BatteryCharging,
  BookSearch,
  Bug,
  Coffee,
  FileDown,
  Gauge,
  Heart,
  Info,
  Megaphone,
  Monitor,
  Moon,
  PlayCircle,
  RefreshCw,
  RotateCcw,
  ScrollText,
  ShieldCheck,
  Sparkles,
  Sun,
  Timer,
} from 'lucide-vue-next'
import { useTheme } from '@/composables/useTheme'
import { loadReadingSettings, useReadingSettings } from '@/composables/useSettings'
import { useMetadataStore } from '@/stores/metadata'
import { useUpdateStore } from '@/stores/update'
import {
  isNativePlayerAvailable,
  nativeOpenAppSettings,
  nativeOpenBatterySettings,
  nativeOpenNotificationSettings,
} from '@/lib/nativePlayer'
import { openExternal } from '@/lib/links'
import { APP_VERSION } from '@/lib/appInfo'
import WhatsNewDialog from '@/components/common/WhatsNewDialog.vue'

const router = useRouter()
const theme = useTheme()
const reading = useReadingSettings()
const metadata = useMetadataStore()
const update = useUpdateStore()
const nativeAvailable = ref(false)
const whatsNewOpen = ref(false)

const REPO_URL = 'https://github.com/dickymuliafiqri/Lips'
const AUTHOR_URL = 'https://github.com/dickymuliafiqri'
const DONATE_URL = 'https://trakteer.id/dickymuliafiqri'
const ISSUES_URL = `${REPO_URL}/issues/new`
const RELEASES_URL = `${REPO_URL}/releases`
const CHANGELOG_URL = `${REPO_URL}/blob/master/CHANGELOG.md`

onMounted(() => {
  void loadReadingSettings()
  void metadata.loadSources()
  let attempts = 0
  const timer = window.setInterval(() => {
    attempts += 1
    if (isNativePlayerAvailable()) {
      nativeAvailable.value = true
      window.clearInterval(timer)
    } else if (attempts >= 25) {
      window.clearInterval(timer)
    }
  }, 200)
})

const SPEED_OPTIONS = [0.75, 1, 1.25, 1.5, 1.75, 2]
const GAP_OPTIONS = [0, 300, 500, 700, 1000]
const FORMAT_OPTIONS = [
  { value: 'mp3', label: 'MP3' },
  { value: 'wav', label: 'WAV' },
] as const
</script>

<template>
  <div class="mx-auto w-full max-w-4xl px-4 py-6 md:px-8 md:py-10">
    <header>
      <div class="eyebrow">Preferences</div>
      <h1 class="font-display mt-1 text-3xl font-semibold md:text-4xl">Settings</h1>
    </header>

    <section class="card mt-6 p-5">
      <h2 class="font-semibold">Appearance</h2>
      <p class="mt-0.5 text-xs text-text-muted">Light, dark, or follow the system.</p>
      <div class="mt-4 flex gap-2">
        <button
          v-for="opt in [
            { value: 'system', label: 'System', icon: Monitor },
            { value: 'light', label: 'Light', icon: Sun },
            { value: 'dark', label: 'Dark', icon: Moon },
          ] as const"
          :key="opt.value"
          class="press flex items-center gap-2 rounded-full px-4 py-2 text-sm font-medium"
          :class="theme.mode.value === opt.value ? 'bg-marmalade text-accent-contrast' : 'bg-surface-2 text-text-muted hover:text-text'"
          @click="theme.setMode(opt.value)"
        >
          <component :is="opt.icon" :size="15" :stroke-width="1.8" /> {{ opt.label }}
        </button>
      </div>
    </section>

    <section class="card mt-4 p-5">
      <div class="flex items-center gap-2">
        <Gauge :size="16" :stroke-width="1.8" class="text-text-muted" />
        <h2 class="font-semibold">Default playback speed</h2>
      </div>
      <p class="mt-0.5 text-xs text-text-muted">Used when playback starts.</p>
      <div class="mt-3 flex flex-wrap gap-1.5">
        <button
          v-for="speed in SPEED_OPTIONS"
          :key="speed"
          class="press rounded-full px-3 py-1.5 text-xs font-semibold"
          :class="reading.settings.value.defaultSpeed === speed ? 'bg-marmalade text-accent-contrast' : 'bg-surface-2 text-text-muted hover:text-text'"
          @click="reading.set('defaultSpeed', speed)"
        >
          {{ speed }}×
        </button>
      </div>
    </section>

    <section class="card mt-4 p-5">
      <div class="flex items-center gap-2">
        <Timer :size="16" :stroke-width="1.8" class="text-text-muted" />
        <h2 class="font-semibold">Pause between paragraphs</h2>
      </div>
      <p class="mt-0.5 text-xs text-text-muted">Silence added between paragraphs when exporting.</p>
      <div class="mt-3 flex flex-wrap gap-1.5">
        <button
          v-for="gap in GAP_OPTIONS"
          :key="gap"
          class="press rounded-full px-3 py-1.5 text-xs font-semibold"
          :class="reading.settings.value.exportGapMs === gap ? 'bg-marmalade text-accent-contrast' : 'bg-surface-2 text-text-muted hover:text-text'"
          @click="reading.set('exportGapMs', gap)"
        >
          {{ gap === 0 ? 'None' : `${gap} ms` }}
        </button>
      </div>
    </section>

    <section class="card mt-4 p-5">
      <div class="flex items-center gap-2">
        <FileDown :size="16" :stroke-width="1.8" class="text-text-muted" />
        <h2 class="font-semibold">Default export format</h2>
      </div>
      <div class="mt-3 flex gap-1.5">
        <button
          v-for="format in FORMAT_OPTIONS"
          :key="format.value"
          class="press rounded-full px-3 py-1.5 text-xs font-semibold"
          :class="reading.settings.value.defaultExportFormat === format.value ? 'bg-marmalade text-accent-contrast' : 'bg-surface-2 text-text-muted hover:text-text'"
          @click="reading.set('defaultExportFormat', format.value)"
        >
          {{ format.label }}
        </button>
      </div>
    </section>

    <section class="card mt-4 p-5">
      <div class="flex items-center justify-between gap-4">
        <div class="flex items-center gap-2">
          <PlayCircle :size="16" :stroke-width="1.8" class="text-text-muted" />
          <div>
            <h2 class="font-semibold">Autoplay next chapter</h2>
            <p class="mt-0.5 text-xs text-text-muted">Keep going when the current chapter finishes.</p>
          </div>
        </div>
        <button
          role="switch"
          :aria-checked="reading.settings.value.autoplayNextChapter"
          class="press relative h-6 w-11 shrink-0 rounded-full transition-colors"
          :class="reading.settings.value.autoplayNextChapter ? 'bg-marmalade' : 'bg-surface-2'"
          @click="reading.set('autoplayNextChapter', !reading.settings.value.autoplayNextChapter)"
        >
          <span
            class="absolute top-0.5 h-5 w-5 rounded-full bg-surface shadow transition-all"
            :class="reading.settings.value.autoplayNextChapter ? 'left-[22px]' : 'left-0.5'"
          />
        </button>
      </div>
      <div class="mt-4 flex items-center justify-between gap-4 border-t border-border pt-4">
        <div class="flex items-center gap-2">
          <Sparkles :size="16" :stroke-width="1.8" class="text-text-muted" />
          <div>
            <h2 class="font-semibold">Auto generate next chapter</h2>
            <p class="mt-0.5 text-xs text-text-muted">
              Make the audio of the next chapter in the background, one chapter ahead at most.
            </p>
          </div>
        </div>
        <button
          role="switch"
          :aria-checked="reading.settings.value.autoGenerateNextChapter"
          class="press relative h-6 w-11 shrink-0 rounded-full transition-colors"
          :class="reading.settings.value.autoGenerateNextChapter ? 'bg-marmalade' : 'bg-surface-2'"
          @click="reading.set('autoGenerateNextChapter', !reading.settings.value.autoGenerateNextChapter)"
        >
          <span
            class="absolute top-0.5 h-5 w-5 rounded-full bg-surface shadow transition-all"
            :class="reading.settings.value.autoGenerateNextChapter ? 'left-[22px]' : 'left-0.5'"
          />
        </button>
      </div>
    </section>

    <section class="card mt-4 p-5">
      <div class="flex items-center gap-2">
        <BookSearch :size="16" :stroke-width="1.8" class="text-text-muted" />
        <h2 class="font-semibold">Metadata sources</h2>
      </div>
      <p class="mt-0.5 text-xs text-text-muted">
        Used when you add a novel, to suggest cover, author and synopsis. Searches run inside the app, not in a browser.
      </p>
      <div class="mt-3 flex flex-col divide-y divide-border">
        <div
          v-for="source in metadata.sources"
          :key="source.id"
          class="flex items-center justify-between gap-4 py-2.5"
        >
          <div class="min-w-0">
            <div class="text-sm font-medium">
              <a :href="source.docsUrl" target="_blank" rel="noreferrer" class="underline decoration-dotted">
                {{ source.name }}
              </a>
            </div>
            <div class="text-xs text-text-muted">{{ source.description }}</div>
          </div>
          <button
            role="switch"
            :aria-checked="metadata.enabledSources.includes(source.id)"
            class="press relative h-6 w-11 shrink-0 rounded-full transition-colors"
            :class="metadata.enabledSources.includes(source.id) ? 'bg-marmalade' : 'bg-surface-2'"
            @click="metadata.toggleSource(source.id)"
          >
            <span
              class="absolute top-0.5 h-5 w-5 rounded-full bg-surface shadow transition-all"
              :class="metadata.enabledSources.includes(source.id) ? 'left-[22px]' : 'left-0.5'"
            />
          </button>
        </div>
        <p v-if="metadata.sources.length === 0" class="py-2.5 text-xs text-text-muted">
          Sources unavailable (outside Tauri or backend not ready).
        </p>
      </div>
    </section>

    <section v-if="nativeAvailable" class="card mt-4 p-5">
      <h2 class="font-semibold">Background playback &amp; generation</h2>
      <p class="mt-0.5 text-xs leading-relaxed text-text-muted">
        While a chapter is being made or played, Lips runs a foreground service so Android keeps it alive with the screen off. On Xiaomi/HyperOS, Oppo and Vivo you may also need to allow autostart and remove battery restrictions, otherwise the system can still stop long jobs.
      </p>
      <div class="mt-3 flex flex-wrap gap-1.5">
        <button class="btn-ghost press !py-2 !text-xs" @click="nativeOpenBatterySettings">
          <BatteryCharging :size="13" /> Battery settings
        </button>
        <button class="btn-ghost press !py-2 !text-xs" @click="nativeOpenNotificationSettings">
          <Bell :size="13" /> Notifications
        </button>
        <button class="btn-ghost press !py-2 !text-xs" @click="nativeOpenAppSettings">
          App settings (autostart)
        </button>
      </div>
    </section>

    <section class="card mt-4 flex flex-wrap items-center justify-between gap-3 p-5">
      <div>
        <h2 class="font-semibold">Storage</h2>
        <p class="mt-0.5 text-xs text-text-muted">
          Database and audio live in the app data folder:
          <code class="rounded bg-surface-2 px-1.5 py-0.5 text-[11px]">com.lips.audiobook</code>.
        </p>
      </div>
      <button class="btn-ghost press !py-2 !text-xs" @click="reading.reset()">
        <RotateCcw :size="13" /> Reset defaults
      </button>
    </section>

    <!-- Support -->
    <section class="card mt-4 p-5">
      <h2 class="font-semibold">Support</h2>
      <p class="mt-0.5 text-xs text-text-muted">
        Lips is free and has no ads. Feedback, a report or a tip all help.
      </p>
      <div class="mt-2 flex flex-col divide-y divide-border">
        <button class="press flex w-full items-center gap-3 py-3 text-left" @click="openExternal(DONATE_URL)">
          <Coffee :size="17" class="shrink-0 text-text-muted" />
          <span class="min-w-0 flex-1">
            <span class="block text-sm font-medium">Support development</span>
            <span class="block text-xs text-text-muted">Buy me a coffee on Trakteer</span>
          </span>
        </button>
        <button class="press flex w-full items-center gap-3 py-3 text-left" @click="openExternal(AUTHOR_URL)">
          <Heart :size="17" class="shrink-0 text-text-muted" />
          <span class="min-w-0 flex-1">
            <span class="block text-sm font-medium">More from the author</span>
            <span class="block text-xs text-text-muted">Other projects on GitHub</span>
          </span>
        </button>
        <button class="press flex w-full items-center gap-3 py-3 text-left" @click="openExternal(ISSUES_URL)">
          <Bug :size="17" class="shrink-0 text-text-muted" />
          <span class="min-w-0 flex-1">
            <span class="block text-sm font-medium">Report a bug</span>
            <span class="block text-xs text-text-muted">Open an issue on GitHub. Attach an exported log if you can.</span>
          </span>
        </button>
      </div>
    </section>

    <!-- About -->
    <section class="card mt-4 p-5">
      <h2 class="font-semibold">About</h2>
      <div class="mt-2 flex flex-col divide-y divide-border">
        <button class="press flex w-full items-center gap-3 py-3 text-left" @click="update.openDialog()">
          <RefreshCw :size="17" class="shrink-0 text-text-muted" />
          <span class="min-w-0 flex-1">
            <span class="block text-sm font-medium">Updates</span>
            <span class="block text-xs text-text-muted">
              {{
                update.status === 'checking'
                  ? 'Checking…'
                  : update.updateAvailable
                    ? `v${update.info?.latestVersion} is available`
                    : update.status === 'up-to-date'
                      ? 'You are on the latest version'
                      : update.status === 'error'
                        ? 'Could not check for updates'
                        : 'Check for a newer version'
              }}
            </span>
          </span>
          <span
            v-if="update.hasUnseenUpdate"
            class="h-2 w-2 shrink-0 rounded-full bg-marmalade"
            aria-label="Update available"
          />
        </button>
        <button class="press flex w-full items-center gap-3 py-3 text-left" @click="whatsNewOpen = true">
          <Megaphone :size="17" class="shrink-0 text-text-muted" />
          <span class="min-w-0 flex-1">
            <span class="block text-sm font-medium">What's new</span>
            <span class="block text-xs text-text-muted">Highlights of the latest version</span>
          </span>
        </button>
        <button class="press flex w-full items-center gap-3 py-3 text-left" @click="router.push('/logs')">
          <ScrollText :size="17" class="shrink-0 text-text-muted" />
          <span class="min-w-0 flex-1">
            <span class="block text-sm font-medium">Logs</span>
            <span class="block text-xs text-text-muted">What the app did, with export</span>
          </span>
        </button>
        <button class="press flex w-full items-center gap-3 py-3 text-left" @click="openExternal(REPO_URL)">
          <ShieldCheck :size="17" class="shrink-0 text-text-muted" />
          <span class="min-w-0 flex-1">
            <span class="block text-sm font-medium">Source code and privacy</span>
            <span class="block text-xs text-text-muted">
              Open source. Text and audio stay on this phone; only title searches and voice downloads use the network
            </span>
          </span>
        </button>
        <button class="press flex w-full items-center gap-3 py-3 text-left" @click="openExternal(CHANGELOG_URL)">
          <Info :size="17" class="shrink-0 text-text-muted" />
          <span class="min-w-0 flex-1">
            <span class="block text-sm font-medium">Changelog</span>
            <span class="block text-xs text-text-muted">Every release and its notes</span>
          </span>
        </button>
        <button class="press flex w-full items-center gap-3 py-3 text-left" @click="openExternal(RELEASES_URL)">
          <FileDown :size="17" class="shrink-0 text-text-muted" />
          <span class="min-w-0 flex-1">
            <span class="block text-sm font-medium">Releases</span>
            <span class="block text-xs text-text-muted">Download the latest APK</span>
          </span>
        </button>
        <div class="flex items-center gap-3 py-3">
          <Info :size="17" class="shrink-0 text-text-muted" />
          <span class="min-w-0 flex-1">
            <span class="block text-sm font-medium">Lips</span>
            <span class="block text-xs text-text-muted">Version {{ APP_VERSION }} · made by dickymuliafiqri</span>
          </span>
        </div>
      </div>
    </section>
  </div>

  <WhatsNewDialog :open="whatsNewOpen" @close="whatsNewOpen = false" />
</template>
