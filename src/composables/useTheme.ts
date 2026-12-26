import { computed, ref, watch } from 'vue'

type ThemeMode = 'system' | 'light' | 'dark'

const STORAGE_KEY = 'lips.theme'
const mode = ref<ThemeMode>((localStorage.getItem(STORAGE_KEY) as ThemeMode) || 'system')
const systemDark = ref(
  typeof window !== 'undefined' && window.matchMedia('(prefers-color-scheme: dark)').matches,
)

if (typeof window !== 'undefined') {
  window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', (event) => {
    systemDark.value = event.matches
  })
}

const isDark = computed(() => (mode.value === 'system' ? systemDark.value : mode.value === 'dark'))

function apply() {
  if (typeof document === 'undefined') return
  document.documentElement.classList.toggle('dark', isDark.value)
  document.documentElement.style.colorScheme = isDark.value ? 'dark' : 'light'
  const meta = document.querySelector('meta[name="theme-color"]')
  if (meta) meta.setAttribute('content', isDark.value ? '#151008' : '#fffaf3')
}

// Apply immediately on module load so the very first paint already has the
// right theme (no white flash on a dark system when mode is "system").
apply()

watch([mode, isDark], () => {
  localStorage.setItem(STORAGE_KEY, mode.value)
  apply()
}, { immediate: true })

export function useTheme() {
  return {
    mode,
    isDark,
    setMode(next: ThemeMode) {
      mode.value = next
    },
  }
}
