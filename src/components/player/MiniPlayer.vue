<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Gauge, Pause, Play, SkipBack, SkipForward, X } from 'lucide-vue-next'
import { truncate } from '@/lib/text'
import { formatDuration } from '@/lib/format'
import { usePlayerStore } from '@/stores/player'
import { useEnginesStore } from '@/stores/engines'
import { useAudioPlayer } from '@/composables/useAudioQueue'
import { nativeGetState } from '@/lib/nativePlayer'
import { saveSpot } from '@/lib/spots'
import { logger } from '@/lib/logger'

const player = usePlayerStore()
const engines = useEnginesStore()
const { bind, onTimeUpdate, onLoadedMetadata, onEnded } = useAudioPlayer()

/** Voice name of the current paragraph, shown next to the elapsed time. */
const currentVoiceName = computed(() => {
  const track = player.current
  if (!track?.voiceId) return ''
  const list = track.engineId ? engines.voices[track.engineId] : undefined
  return list?.find((v) => v.id === track.voiceId)?.name ?? track.voiceId
})

watch(
  () => player.current?.engineId,
  (engineId) => {
    if (engineId && !engines.voices[engineId]) void engines.loadVoices(engineId)
  },
  { immediate: true },
)

/* Native backend: poll authoritative state while visible; the native
 * service advances tracks by itself while the webview is paused. */
let nativeTimer: number | null = null
let lastSpotSavedAt = 0
let lastSpotSegmentId: string | null = null

function syncNative() {
  if (!player.nativeMode) return
  const state = nativeGetState()
  if (state) player.syncFromNative(state)
  else logger.warn('lips::player', 'native state unavailable during sync')
  // Persist the spot from the same poll that drives the UI, throttled: the
  // native service also writes spots every few seconds.
  const track = player.current
  const now = Date.now()
  if (
    track &&
    player.playing &&
    (track.segmentId !== lastSpotSegmentId || now - lastSpotSavedAt >= 2000)
  ) {
    lastSpotSavedAt = now
    lastSpotSegmentId = track.segmentId
    saveSpot(track.chapterId, {
      segmentId: track.segmentId,
      idx: track.idx,
      positionMs: Math.round(player.currentTime * 1000),
      speed: player.speed,
      updatedAt: now,
    })
  }
}

function onVisibility() {
  if (document.visibilityState === 'visible') syncNative()
}

onMounted(() => {
  nativeTimer = window.setInterval(syncNative, 500)
  document.addEventListener('visibilitychange', onVisibility)
})

onBeforeUnmount(() => {
  if (nativeTimer) window.clearInterval(nativeTimer)
  document.removeEventListener('visibilitychange', onVisibility)
})

watch(
  () => player.nativeMode,
  (isNative) => {
    if (isNative) syncNative()
  },
)

const MIN_SPEED = 0.5
const MAX_SPEED = 2.5
const speedOpen = ref(false)

/**
 * The slider is laid out symmetrically around 1x: the left half spans
 * 0.5x-1x and the right half 1x-2.5x, so "1x" sits exactly under the center
 * marker and the knob is at 50% for the default speed.
 */
const tilt = computed(() => {
  const s = player.speed
  if (s <= 1) return 0.5 * ((s - MIN_SPEED) / (1 - MIN_SPEED))
  return 0.5 + 0.5 * ((s - 1) / (MAX_SPEED - 1))
})

/** Inverse of `tilt`: 0..1 position on the track -> speed. */
function speedFromRatio(ratio: number): number {
  const r = Math.min(1, Math.max(0, ratio))
  if (r <= 0.5) return MIN_SPEED + (r / 0.5) * (1 - MIN_SPEED)
  return 1 + ((r - 0.5) / 0.5) * (MAX_SPEED - 1)
}

/** Drag the knob: the pointer x position across the track sets the speed. */
function dragSpeed(event: PointerEvent) {
  const el = event.currentTarget as HTMLElement
  const rect = el.getBoundingClientRect()
  const speed = speedFromRatio((event.clientX - rect.left) / rect.width)
  player.setSpeed(Math.round(speed * 20) / 20)
}

function tiltFromKey(event: KeyboardEvent) {
  if (event.key === 'ArrowLeft' || event.key === 'ArrowDown') {
    event.preventDefault()
    player.setSpeed(Math.round((player.speed - 0.05) * 20) / 20)
  } else if (event.key === 'ArrowRight' || event.key === 'ArrowUp') {
    event.preventDefault()
    player.setSpeed(Math.round((player.speed + 0.05) * 20) / 20)
  }
}

function resetSpeed() {
  player.setSpeed(1)
}

let dragging = false
function startDrag(event: PointerEvent) {
  dragging = true
  ;(event.target as HTMLElement).setPointerCapture(event.pointerId)
  dragSpeed(event)
}
function moveDrag(event: PointerEvent) {
  if (dragging) dragSpeed(event)
}
function endDrag() {
  dragging = false
}
</script>

<template>
  <div v-if="player.current" class="border-t border-border bg-surface">
    <audio
      v-if="!player.nativeMode"
      :ref="(el) => bind(el as HTMLAudioElement | null)"
      data-mini-player
      preload="auto"
      class="hidden"
      @timeupdate="onTimeUpdate"
      @loadedmetadata="onLoadedMetadata"
      @ended="onEnded"
    />

    <div class="mx-auto flex w-full max-w-5xl items-center gap-3 px-4 py-2.5">
      <button
        class="press flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-marmalade text-accent-contrast"
        :aria-label="player.playing ? 'Pause' : 'Play'"
        @click="player.toggle()"
      >
        <Pause v-if="player.playing" :size="18" />
        <Play v-else :size="18" class="translate-x-0.5" />
      </button>

      <div class="min-w-0 flex-1">
        <div class="flex items-center justify-between gap-2 text-[11px] text-text-muted">
          <span class="truncate text-xs font-medium text-text">
            {{ truncate(player.current.text, 80) }}
          </span>
          <span class="shrink-0 tabular-nums">
            <template v-if="currentVoiceName">{{ currentVoiceName }} · </template>{{ formatDuration(player.currentTime * 1000) }} / {{ formatDuration(player.current.durationMs) }}
          </span>
        </div>
        <div class="mt-1.5 h-1 w-full overflow-hidden rounded-full bg-surface-2">
          <div
            class="h-full rounded-full bg-marmalade transition-[width] duration-150"
            :style="{ width: `${player.progressPercent}%` }"
          />
        </div>
      </div>

      <div class="flex shrink-0 items-center gap-0.5">
        <!-- Speed tilt: panel opens centered above the button -->
        <div class="relative flex items-center justify-center">
          <button
            class="press flex items-center gap-1 rounded-full px-2 py-1.5 text-[11px] font-semibold text-text-muted hover:bg-surface-2"
            title="Playback speed (drag to change)"
            :aria-expanded="speedOpen"
            @click="speedOpen = !speedOpen"
          >
            <Gauge :size="14" :stroke-width="1.8" />
            {{ player.speed.toFixed(2).replace(/0$/, '') }}×
          </button>

          <!-- Centered above the player bar (fixed so it never overflows the
               screen edge on mobile, where the button sits near the right). -->
          <div
            v-if="speedOpen"
            class="fixed bottom-36 left-1/2 z-40 w-64 max-w-[calc(100vw-2rem)] -translate-x-1/2 rounded-2xl border border-border bg-surface p-3 shadow-xl md:bottom-24"
          >
            <div class="flex items-center justify-between text-[11px] font-semibold text-text-muted">
              <span>Speed</span>
              <span class="tabular-nums text-text">{{ player.speed.toFixed(2) }}×</span>
            </div>
            <div
              class="tilt mt-2"
              role="slider"
              tabindex="0"
              aria-label="Playback speed"
              :aria-valuemin="MIN_SPEED"
              :aria-valuemax="MAX_SPEED"
              :aria-valuenow="player.speed"
              @pointerdown="startDrag"
              @pointermove="moveDrag"
              @pointerup="endDrag"
              @pointercancel="endDrag"
              @keydown="tiltFromKey"
            >
              <div class="tilt-track">
                <div class="tilt-fill" :style="{ width: `${tilt * 100}%` }" />
                <div class="tilt-center" />
                <div class="tilt-knob" :style="{ left: `${tilt * 100}%` }" />
              </div>
            </div>
            <div class="mt-1 flex justify-between text-[10px] text-text-muted">
              <span>{{ MIN_SPEED }}×</span>
              <span>1×</span>
              <span>{{ MAX_SPEED }}×</span>
            </div>
            <button class="press mt-2 w-full rounded-full bg-surface-2 py-1 text-[11px] font-semibold text-text-muted hover:text-text" @click="resetSpeed">
              Back to 1×
            </button>
          </div>
        </div>

        <button
          class="press rounded-full p-2 text-text-muted hover:bg-surface-2 disabled:opacity-40"
          :disabled="!player.hasPrev"
          aria-label="Previous paragraph"
          @click="player.prev()"
        >
          <SkipBack :size="17" :stroke-width="1.8" />
        </button>
        <button
          class="press rounded-full p-2 text-text-muted hover:bg-surface-2 disabled:opacity-40"
          :disabled="!player.hasNext"
          aria-label="Next paragraph"
          @click="player.next()"
        >
          <SkipForward :size="17" :stroke-width="1.8" />
        </button>
        <button
          class="press rounded-full p-2 text-text-muted hover:bg-surface-2"
          aria-label="Close player"
          @click="player.clear()"
        >
          <X :size="17" :stroke-width="1.8" />
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.tilt {
  touch-action: none;
  cursor: ew-resize;
  padding: 6px 0;
}

.tilt:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
  border-radius: 0.5rem;
}

.tilt-track {
  position: relative;
  height: 0.5rem;
  border-radius: 9999px;
  background: var(--surface-2);
  overflow: visible;
}

.tilt-fill {
  position: absolute;
  inset: 0 auto 0 0;
  border-radius: 9999px;
  background: var(--accent);
}

.tilt-center {
  position: absolute;
  top: 50%;
  left: 50%;
  width: 1px;
  height: 0.75rem;
  transform: translate(-50%, -50%);
  background: var(--border-strong);
}

.tilt-knob {
  position: absolute;
  top: 50%;
  width: 1rem;
  height: 1rem;
  border-radius: 9999px;
  border: 2px solid var(--accent);
  background: var(--surface);
  transform: translate(-50%, -50%);
  box-shadow: 0 1px 3px rgb(0 0 0 / 0.25);
}
</style>
