import { isTauri } from '@tauri-apps/api/core'
import { createMockBridge } from './mock'
import { createTauriBridge } from './tauri'
import type { DeviceBridge } from './types'

/**
 * The real device inside the Tauri app, the fake one in a browser.
 * `?mock=1` forces the fake one, also inside the app.
 */
export function createBridge(): DeviceBridge {
  const forceMock = new URLSearchParams(window.location.search).has('mock')
  if (isTauri() && !forceMock) return createTauriBridge()
  return createMockBridge()
}
