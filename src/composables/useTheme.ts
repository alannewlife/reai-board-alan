import { reactive, watch } from 'vue'

export type ThemeSetting = 'light' | 'dark' | 'system'

/** What one click on the toggle does: light → dark → follow the system → light. */
export function nextTheme(current: ThemeSetting): ThemeSetting {
  return current === 'light' ? 'dark' : current === 'dark' ? 'system' : 'light'
}

/** Each setting in words: what it is, and what a click does from there. */
export const THEME_WORDS: Record<ThemeSetting, { now: string; next: string }> = {
  light: { now: '浅色', next: '切到深色' },
  dark: { now: '深色', next: '跟随系统' },
  system: { now: '跟随系统', next: '切到浅色' },
}

const STORAGE_KEY = 'reai-board-alan:theme'

function load(): ThemeSetting {
  try {
    const saved = localStorage.getItem(STORAGE_KEY)
    if (saved === 'light' || saved === 'dark' || saved === 'system') return saved
  } catch {
    // Storage can be unavailable (private mode); fall through to the default.
  }
  return 'system'
}

const systemDark = window.matchMedia('(prefers-color-scheme: dark)')

const theme = reactive({
  setting: load(),
  systemPrefersDark: systemDark.matches,
})

systemDark.addEventListener('change', (event) => {
  theme.systemPrefersDark = event.matches
})

/** `light` or `dark`, after resolving `system`. */
export function effectiveTheme(): 'light' | 'dark' {
  if (theme.setting === 'system') return theme.systemPrefersDark ? 'dark' : 'light'
  return theme.setting
}

function apply() {
  document.documentElement.dataset.theme = effectiveTheme()
  try {
    localStorage.setItem(STORAGE_KEY, theme.setting)
  } catch {
    // Not persistable; the choice still applies for this session.
  }
}

const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)')

/**
 * When the colors flip, the page is out of focus for a moment and sharpens
 * again (220 ms), so the change reads as one move and not as a cut.
 */
function reveal() {
  if (reducedMotion.matches) return
  document.body.animate([{ filter: 'blur(4px)' }, { filter: 'blur(0px)' }], {
    duration: 220,
    easing: 'cubic-bezier(0.23, 1, 0.32, 1)',
  })
}

// Apply on load and whenever the setting or the system preference changes.
// What is on screen only moves when it really changes: light to "follow the
// system" on a light Mac looks the same, so it does not go out of focus.
let shown: 'light' | 'dark' | null = null
watch([() => theme.setting, () => theme.systemPrefersDark], () => {
  apply()
  const now = effectiveTheme()
  if (shown !== null && shown !== now) reveal()
  shown = now
}, { immediate: true })

export function useTheme() {
  return {
    get setting() {
      return theme.setting
    },
    set setting(value: ThemeSetting) {
      theme.setting = value
    },
  }
}
