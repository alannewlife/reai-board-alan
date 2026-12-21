/** Talks to the real keyboard through the Tauri backend. */

import { getVersion } from '@tauri-apps/api/app'
import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { KeyBinding } from './protocol'
import type { AppInfo, AppList, BridgeEvent, DeviceBridge } from './types'

export function createTauriBridge(): DeviceBridge {
  let unlisten: UnlistenFn | null = null
  return {
    async start(onEvent) {
      if (unlisten) await unlisten()
      unlisten = await listen<BridgeEvent>('board-event', (event) => onEvent(event.payload))
      await invoke('board_start')
    },
    async stop() {
      await invoke('board_stop')
      unlisten?.()
      unlisten = null
    },
    async readKeyConfig() {
      return invoke<KeyBinding[]>('read_key_config')
    },
    async writeKeyBinding(index, binding) {
      return invoke<KeyBinding[]>('write_key_binding', { index, binding })
    },
    async resetKeyConfig() {
      return invoke<KeyBinding[]>('reset_key_config')
    },
    async installMic() {
      await invoke('install_mic')
    },
    async uninstallMic() {
      await invoke('uninstall_mic')
    },
    async retryAfterConflict() {
      await invoke('retry_after_conflict')
    },
    async accessStatus() {
      return invoke<boolean>('access_status')
    },
    async requestAccess() {
      await invoke('access_request')
    },
    async openAccessSettings() {
      await invoke('access_open_settings')
    },
    async openInputMonitoringSettings() {
      await invoke('input_monitoring_open_settings')
    },
    async appPath() {
      return invoke<string>('access_app_path')
    },
    async pressAction(action) {
      await invoke('press_action', { action })
    },
    async simulateChord(held, trigger, profile) {
      await invoke('simulate_chord', { held, trigger, profile })
    },
    async listApps() {
      return invoke<AppList>('list_apps')
    },
    async pickApp() {
      return invoke<AppInfo | null>('pick_app')
    },
    async appNamed(bundleId) {
      return invoke<AppInfo | null>('app_named', { bundleId })
    },
    async appIcon(path) {
      return invoke<string | null>('app_icon', { path })
    },
  }
}

/** The Tauri backend's `quit_app` command (tray menu "退出"). */
export function quitApp(): Promise<void> {
  return invoke('quit_app')
}

/** The version the app bundle carries — what Finder says of it too. */
export function appVersion(): Promise<string> {
  return getVersion()
}

export { isTauri }
