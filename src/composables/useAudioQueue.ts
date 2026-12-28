import { onBeforeUnmount, ref, watch } from 'vue'
import { convertFileSrc } from '@tauri-apps/api/core'
import { usePlayerStore } from '@/stores/player'
import { logger } from '@/lib/logger'

/**
 * Drives a single <audio> element from the player store.
 * Mount it once (MiniPlayer) and bind the returned ref, or pass your own
 * element with `bind(el)` from a view.
 */
export function useAudioPlayer(ownElement = true) {
  const player = usePlayerStore()
  const audio = ref<HTMLAudioElement | null>(null)

  function applySpeed() {
    const el = audio.value
    if (el) el.playbackRate = player.speed
  }

  function syncSource() {
    const el = audio.value
    const track = player.current
    if (!el) return
    if (!track) {
      el.removeAttribute('src')
      el.load()
      return
    }
    const base = convertFileSrc(track.audioFile)
    // The asset URL is the same for a re-rendered paragraph; the query string
    // forces the webview to drop the old decoded audio.
    const src = track.updatedAt ? `${base}?v=${track.updatedAt}` : base
    if (el.src !== src) {
      el.src = src
      el.load()
    }
    applySpeed()
    if (player.playing) {
      el.play().catch((e) => {
        /* autoplay blocked or file missing */
        logger.warn('lips::audio', 'play() rejected', {
          segmentId: track.segmentId,
          error: String(e),
        })
      })
    }
  }

  watch(
    () => (player.current ? `${player.current.segmentId}|${player.current.audioFile}|${player.current.updatedAt}` : ''),
    () => syncSource(),
  )

  watch(
    () => player.playing,
    (playing) => {
      const el = audio.value
      if (!el) return
      if (playing)
        el.play().catch((e) =>
          logger.warn('lips::audio', 'resume rejected', { error: String(e) }),
        )
      else el.pause()
    },
  )

  watch(
    () => player.speed,
    () => applySpeed(),
  )

  function onTimeUpdate() {
    const el = audio.value
    if (el) player.currentTime = el.currentTime
  }

  function onLoadedMetadata() {
    const el = audio.value
    if (!el) return
    player.duration = Number.isFinite(el.duration) ? el.duration : 0
    const seekTo = player.consumePendingSeek()
    if (seekTo != null) {
      el.currentTime = seekTo
      player.currentTime = seekTo
    }
    applySpeed()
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
    player.registerSeek((seconds: number) => {
      const target = audio.value
      if (!target) return
      target.currentTime = seconds
      player.currentTime = seconds
    })
    if (el) syncSource()
  }

  if (ownElement) {
    onBeforeUnmount(() => {
      audio.value?.pause()
    })
  }

  return {
    audio,
    bind,
    seek,
    onTimeUpdate,
    onLoadedMetadata,
    onEnded,
  }
}
