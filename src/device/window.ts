import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'

/** What the app calls its two windows (`src-tauri/src/lib.rs`, `editor.rs`). */
export const MAIN = 'main'
export const CONFIGURATION = 'configuration'

/**
 * Whether this page is the configuration window — the one a key's settings, the
 * chords or the application profiles are edited in — rather than the main one.
 * In a browser there is only ever the main one.
 */
export const isConfigurationWindow = isTauri() && getCurrentWindow().label === CONFIGURATION
