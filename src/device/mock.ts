/**
 * A fake keyboard for developing the UI in a plain browser. It mirrors the
 * reference design's state: connected over USB, firmware 1.75, knob unbound,
 * everything else factory default.
 */

import { cloneBindings, factoryDefaults, UNBOUND, type KeyBinding } from './protocol'
import type { BoardMode, BridgeEvent, DeviceBridge, SearchState } from './types'

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms))

export function createMockBridge(): DeviceBridge {
  let emit: ((event: BridgeEvent) => void) | null = null
  let bindings: KeyBinding[] = factoryDefaults()
  for (const index of [0, 1, 2]) bindings[index] = { ...UNBOUND }
  let micInstalled = true
  let access: boolean | null = null
  let streamingTimer: ReturnType<typeof setTimeout> | undefined

  const push = (event: BridgeEvent) => emit?.(event)

  const mic = (): BridgeEvent => ({
    type: 'mic',
    mic: { installed: micInstalled, status: micInstalled ? 'streaming' : 'idle' },
  })

  function connect() {
    push({ type: 'connection', connection: 'usb', deviceInfo: { connection: 'usb', firmwareVersion: '1.75', battery: 98, charging: false, chipId: 'CC8A2B19' } })
    push({ type: 'bindings', bindings: cloneBindings(bindings) })
    push({ type: 'mode', mode: 'CHAT' })
    push({ type: 'mic', mic: { installed: micInstalled, status: 'idle' } })
    streamingTimer = setTimeout(() => push(mic()), 1500)
  }

  const bridge: DeviceBridge = {
    async start(onEvent) {
      emit = onEvent
      await wait(500)
      connect()
    },
    async stop() {
      clearTimeout(streamingTimer)
      emit = null
    },
    async readKeyConfig() {
      await wait(300)
      return cloneBindings(bindings)
    },
    async writeKeyBinding(index, binding) {
      await wait(400)
      bindings[index] = { ...binding }
      return cloneBindings(bindings)
    },
    async resetKeyConfig() {
      await wait(500)
      bindings = factoryDefaults()
      return cloneBindings(bindings)
    },
    async installMic() {
      await wait(800)
      micInstalled = true
      push({ type: 'mic', mic: { installed: true, status: 'idle' } })
      streamingTimer = setTimeout(() => push(mic()), 800)
    },
    async uninstallMic() {
      await wait(800)
      micInstalled = false
      push({ type: 'mic', mic: { installed: false, status: 'idle' } })
    },
    async retryAfterConflict() {},
    // Nothing presses keys in a browser; `null` says so unless a test sets it.
    async accessStatus() {
      return access
    },
    async requestAccess() {},
    async openAccessSettings() {},
    async openInputMonitoringSettings() {},
    async appPath() {
      return null
    },
    async pressAction() {},
    async simulateChord(held, trigger) {
      // What the keyboard would report; the window only previews it here.
      for (const key of held) {
        push({ type: 'key', index: key, pressed: true })
        await wait(60)
      }
      push({ type: 'key', index: trigger, pressed: true })
      await wait(40)
      push({ type: 'key', index: trigger, pressed: false })
      await wait(60)
      for (const key of [...held].reverse()) push({ type: 'key', index: key, pressed: false })
    },
  }

  // Dev-only handles for exercising the UI from the browser console, e.g.
  // `__mockBoard.press(3, true)`.
  ;(window as unknown as { __mockBoard: unknown }).__mockBoard = {
    press(index: number, pressed: boolean) {
      push({ type: 'key', index, pressed })
    },
    setMode(mode: BoardMode) {
      push({ type: 'mode', mode })
    },
    error(message: string) {
      push({ type: 'error', message })
    },
    /** Pretends the app may (not) press keys; the window looks again when it regains focus. */
    access(value: boolean | null) {
      access = value
    },
    conflict(holders: string[] | null) {
      // The real backend reports an empty list once the other apps are gone.
      push({ type: 'conflict', holders: holders ?? [] })
      if (!holders) connect()
    },
    disconnect() {
      push({ type: 'connection', connection: null, deviceInfo: null })
    },
    /** What Alan does about a keyboard that is not connected: the line under "连接状态" follows it. */
    search(search: SearchState) {
      push({ type: 'search', search })
    },
    connect() {
      connect()
    },
  }

  return bridge
}
