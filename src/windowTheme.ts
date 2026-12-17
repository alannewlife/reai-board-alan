import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { watch } from 'vue'
import { effectiveTheme } from './composables/useTheme'

/**
 * Keeps native chrome (scrollbars, dialogs) in the same theme as the page.
 * The menu bar icon and close-to-hide live in the Rust side (src-tauri/src/tray.rs),
 * so a page reload can neither duplicate the icon nor change what closing does.
 */
export function syncWindowTheme() {
  if (!isTauri()) return
  const win = getCurrentWindow()
  watch(effectiveTheme, (theme) => void win.setTheme(theme), { immediate: true })
}
