<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  DEFAULT_SPEED_PX_PER_SECOND,
  runningTextDuration,
  shouldRun,
} from '@/lib/runningText'

/**
 * A single-line text that scrolls back and forth when it does not fit, so a
 * long novel / volume / chapter title can be read completely. Short text
 * renders as plain text; with reduced motion it falls back to an ellipsis.
 */
const props = withDefaults(
  defineProps<{
    text: string
    tag?: string
    speed?: number
    /** Class applied to the outer element. */
    class?: string
  }>(),
  { tag: 'span', speed: DEFAULT_SPEED_PX_PER_SECOND, class: '' },
)

const outer = ref<HTMLElement | null>(null)
const inner = ref<HTMLElement | null>(null)
const running = ref(false)
const distance = ref(0)
const duration = ref(0)

let observer: ResizeObserver | null = null

function measure() {
  const outerEl = outer.value
  const innerEl = inner.value
  if (!outerEl || !innerEl) return
  const innerWidth = innerEl.scrollWidth
  const outerWidth = outerEl.clientWidth
  if (shouldRun(innerWidth, outerWidth)) {
    distance.value = Math.ceil(innerWidth - outerWidth)
    duration.value = runningTextDuration(distance.value, props.speed)
    running.value = true
  } else {
    running.value = false
    distance.value = 0
    duration.value = 0
  }
}

function scheduleMeasure() {
  void nextTick(measure)
}

onMounted(() => {
  scheduleMeasure()
  if (typeof ResizeObserver !== 'undefined' && outer.value) {
    observer = new ResizeObserver(() => measure())
    observer.observe(outer.value)
  }
})

onBeforeUnmount(() => {
  observer?.disconnect()
  observer = null
})

watch(
  () => props.text,
  () => scheduleMeasure(),
)

defineExpose({ running, distance, duration })
</script>

<template>
  <component
    :is="tag"
    ref="outer"
    class="running-text"
    :class="[props.class, running ? 'is-running' : '']"
    :style="
      running
        ? {
            '--running-distance': `${distance}px`,
            '--running-duration': `${duration}s`,
          }
        : undefined
    "
    :title="text"
  >
    <span ref="inner" class="running-text-inner">{{ text }}</span>
  </component>
</template>
