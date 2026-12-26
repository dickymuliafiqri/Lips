import { onBeforeUnmount, ref, watch } from 'vue'
import { convertFileSrc } from '@tauri-apps/api/core'
import { usePlayerStore } from '@/stores/player'

/**
 * Drives a single <audio> element from the player store.
 * Mount it once (MiniPlayer) and bind the returned ref.
 */
export function useAudioPlayer() {
  const player = usePlayerStore()
  const audio = ref<HTMLAudioElement | null>(null)

  function syncSource() {
    const el = audio.value
    const track = player.current
    if (!el) return
    if (!track) {
      el.removeAttribute('src')
      el.load()
      return
    }
    const src = convertFileSrc(track.audioFile)
    if (el.src !== src) {
      el.src = src
      el.load()
    }
    if (player.playing) {
      el.play().catch(() => {
        /* autoplay blocked or file missing */
      })
    }
  }

  watch(
    () => player.current?.audioFile,
    () => syncSource(),
  )

  watch(
    () => player.playing,
    (playing) => {
      const el = audio.value
      if (!el) return
      if (playing) el.play().catch(() => {})
      else el.pause()
    },
  )

  function onTimeUpdate() {
    const el = audio.value
    if (el) player.currentTime = el.currentTime
  }

  function onLoadedMetadata() {
    const el = audio.value
    if (el) player.duration = Number.isFinite(el.duration) ? el.duration : 0
  }

  function onEnded() {
    player.handleEnded()
  }

  function seek(seconds: number) {
    const el = audio.value
    if (el) {
      el.currentTime = seconds
      player.currentTime = seconds
    }
  }

  function bind(el: HTMLAudioElement | null) {
    audio.value = el
    if (el) syncSource()
  }

  onBeforeUnmount(() => {
    audio.value?.pause()
  })

  return {
    audio,
    bind,
    seek,
    onTimeUpdate,
    onLoadedMetadata,
    onEnded,
  }
}
