<script setup lang="ts">
import { onBeforeUnmount, onMounted } from 'vue'
import { call, isTauri } from '@/lib/tauri'
import { usePlayerStore } from '@/stores/player'

interface PlaybackState {
  chapterId: string | null
  segmentId: string | null
  positionMs: number
  speed: number
}

const player = usePlayerStore()
let timer: number | null = null

async function restore() {
  if (!isTauri()) return
  try {
    const saved = await call<PlaybackState>('get_playback_state')
    player.setSpeed(saved.speed || 1)
    // The chapter view resumes from this when it opens.
    sessionStorage.setItem('lips:resume', JSON.stringify(saved))
  } catch {
    /* first run: nothing saved */
  }
}

async function save() {
  if (!isTauri() || !player.current) return
  const state: PlaybackState = {
    chapterId: player.current.chapterId,
    segmentId: player.current.segmentId,
    positionMs: Math.round(player.currentTime * 1000),
    speed: player.speed,
  }
  try {
    await call<void>('save_playback_state', { state })
  } catch {
    /* best effort */
  }
}

onMounted(() => {
  void restore()
  timer = window.setInterval(() => void save(), 5000)
})

onBeforeUnmount(() => {
  if (timer) window.clearInterval(timer)
  void save()
})
</script>

<template>
  <span class="hidden" />
</template>
