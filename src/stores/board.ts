import { reactive } from 'vue'
import { createBridge } from '../device'
import { cloneBindings, describeAction, factoryDefaults, type AppAction, type KeyBinding } from '../device/protocol'
import type { BoardMode, BridgeEvent, ConnectionKind, DeviceBridge, DeviceInfo, MicState, SearchState } from '../device/types'
import { logError, logInfo } from '../log'

/** Everything the window shows about the keyboard. */
export const board = reactive({
  connection: null as ConnectionKind | null,
  deviceInfo: null as DeviceInfo | null,
  mic: { installed: false, status: 'idle' } as MicState,
  /** 12 entries, index = physical key. Empty until the keyboard is read. */
  bindings: [] as KeyBinding[],
  pressed: [] as number[],
  mode: null as BoardMode | null,
  busy: false,
  /** Other keyboard apps that are open; non-null means we stay off the board. */
  conflict: null as string[] | null,
  selectedKey: null as number | null,
  /**
   * Whether macOS lets the app press keys for a rule (Privacy & Security →
   * Accessibility); `null` where nothing presses keys, i.e. in a browser.
   */
  access: null as boolean | null,
  /** Where the app is on disk, when that is worth knowing (development builds). */
  appPath: null as string | null,
  /**
   * Why the keyboard cannot be used right now, when only the person can fix
   * it (a permission the system has to be asked for). Cleared once it connects.
   */
  blocker: null as string | null,
  /** What Alan does about a keyboard that is not connected; the line under "连接状态" says so. */
  search: 'usb_only' as SearchState,
  toast: null as { text: string; kind: 'error' | 'info'; inline?: boolean } | null,
})

let bridge: DeviceBridge | null = null
let toastTimer: ReturnType<typeof setTimeout> | undefined

export function isPressed(index: number): boolean {
  return board.pressed.includes(index)
}

function onEvent(event: BridgeEvent) {
  if (import.meta.env.DEV) logInfo('[board]', event.type, event)
  switch (event.type) {
    case 'connection':
      board.connection = event.connection
      board.deviceInfo = event.deviceInfo
      if (!event.connection) {
        board.pressed = []
        board.mode = null
      } else {
        board.blocker = null
      }
      break
    case 'bindings':
      board.bindings = cloneBindings(event.bindings)
      break
    case 'key':
      board.pressed = event.pressed ? [...board.pressed, event.index] : board.pressed.filter((i) => i !== event.index)
      break
    case 'mode':
      board.mode = event.mode
      break
    case 'mic':
      board.mic = event.mic
      break
    case 'conflict':
      // An empty list means the other apps are gone and the keyboard is free again.
      board.conflict = event.holders.length > 0 ? event.holders : null
      if (board.conflict) {
        board.connection = null
        board.deviceInfo = null
        board.pressed = []
        board.mode = null
      }
      board.blocker = null
      break
    case 'search':
      // In the log outside development too: it is how one reads afterwards what
      // the window was told about a keyboard that was not connected.
      if (!import.meta.env.DEV) logInfo('[board] search', event.search)
      board.search = event.search
      break
    case 'executed': {
      if (event.error === null) {
        // A scroll is not pressed so much as done: "已向上滚动" reads better than "已按出 向上滚动".
        const what = describeAction(event.action)
        showToast(event.action.kind === 'scroll' ? `已${what}` : `已按出 ${what}`, 'info', 1600, true)
        break
      }
      // The usual reason is a missing permission; say so in the window's words.
      void refreshAccess().then(() => {
        const reason = board.access === false ? ACCESS_HINT : event.error
        showToast(`没有${event.action.kind === 'scroll' ? '滚动' : '按出来'}：${reason}`, 'error', undefined, true)
      })
      break
    }
    case 'selection':
      showToast(event.active ? '已开启选择' : '已关闭选择', 'info', 1600, true)
      break
    case 'notice':
      showToast(event.message, 'info', 8000)
      break
    case 'error':
      // Something only the person can fix stays written under "键盘" instead
      // of coming back as a toast every time the keyboard is tried again.
      if (event.message.startsWith(PERMISSION_PREFIX)) {
        if (board.blocker !== event.message) showToast(event.message, 'error', 8000)
        board.blocker = event.message
        break
      }
      showToast(event.message, 'error')
      break
  }
}

export function showToast(
  text: string,
  kind: 'error' | 'info' = 'info',
  duration = kind === 'error' ? 6000 : 2500,
  inline = false,
) {
  clearTimeout(toastTimer)
  board.toast = { text, kind, inline }
  toastTimer = setTimeout(() => {
    board.toast = null
  }, duration)
}

/** How the backend marks an error the person has to fix in System Settings. */
const PERMISSION_PREFIX = '需要「'

export async function openInputMonitoringSettings(): Promise<void> {
  try {
    await bridge?.openInputMonitoringSettings()
  } catch (error) {
    showToast(`打不开系统设置：${describeError(error)}`, 'error')
  }
}

/** What the person has to do before the app may press keys. */
export const ACCESS_HINT = '在「系统设置 → 隐私与安全性 → 辅助功能」里允许本应用'

export async function initBoard() {
  if (bridge) return
  bridge = createBridge()
  try {
    await bridge.start(onEvent)
  } catch (error) {
    showToast(`无法启动键盘服务：${error instanceof Error ? error.message : String(error)}`, 'error')
  }
  // Permission is granted in System Settings, i.e. while this window is in the
  // background: look again whenever it comes back.
  await refreshAccess()
  board.appPath = import.meta.env.DEV ? await bridge.appPath().catch(() => null) : null
  window.addEventListener('focus', () => void refreshAccess())
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') void refreshAccess()
  })
}

export async function refreshAccess(): Promise<void> {
  if (!bridge) return
  try {
    board.access = await bridge.accessStatus()
  } catch (error) {
    logError('无法查询辅助功能权限', error)
  }
}

/**
 * Asks for permission: macOS's prompt, then the list to finish in. (A
 * development build gets no prompt, only the list.)
 */
export async function requestAccess(): Promise<void> {
  try {
    await bridge?.requestAccess()
    await bridge?.openAccessSettings()
  } catch (error) {
    showToast(`打不开授权设置：${describeError(error)}`, 'error')
  }
}

export async function openAccessSettings(): Promise<void> {
  await bridge?.openAccessSettings()
}

/** Presses an action now, to try it. The result arrives as an `executed` event. */
export async function pressNow(action: AppAction): Promise<void> {
  try {
    await bridge?.pressAction(action)
  } catch (error) {
    showToast(`没有按出来：${describeError(error)}`, 'error')
  }
}

/**
 * Plays a chord through the rules of the profile being edited — the one it
 * will be saved to — as if the keyboard had sent it; the app answers as it
 * would for real.
 */
export async function tryChord(held: number[], trigger: number, profile: string | null = null): Promise<void> {
  try {
    await bridge?.simulateChord(held, trigger, profile)
  } catch (error) {
    showToast(`试不了：${describeError(error)}`, 'error')
  }
}

export function describeError(error: unknown): string {
  if (typeof error === 'string') return error
  if (error && typeof error === 'object' && 'message' in error) return String((error as { message: unknown }).message)
  return String(error)
}

/** Writes one key to the keyboard and keeps what it reads back; throws if that fails. */
async function writeBinding(index: number, binding: KeyBinding): Promise<void> {
  if (!bridge) return
  board.bindings = cloneBindings(await bridge.writeKeyBinding(index, binding))
}

/** Saves one key on the keyboard and reports whether the write succeeded. */
export async function saveBinding(index: number, binding: KeyBinding): Promise<boolean> {
  if (!bridge) return false
  board.busy = true
  try {
    await writeBinding(index, binding)
    return true
  } catch (error) {
    showToast(`写入失败：${describeError(error)}`, 'error')
    return false
  } finally {
    board.busy = false
  }
}

/**
 * The keyboard keeps this key on a code the app presses it by: its factory
 * code, which the system ignores. Throws if the keyboard cannot take it now.
 */
export async function keepOnFactoryCode(index: number): Promise<void> {
  await writeBinding(index, factoryDefaults()[index])
}

export async function resetToDefault(): Promise<void> {
  if (!bridge) return
  board.busy = true
  try {
    board.bindings = cloneBindings(await bridge.resetKeyConfig())
    showToast('已恢复出厂键位', 'info')
  } catch (error) {
    showToast(`恢复默认失败：${describeError(error)}`, 'error')
  } finally {
    board.busy = false
  }
}

export async function installMic(): Promise<void> {
  if (!bridge) return
  board.busy = true
  try {
    await bridge.installMic()
  } catch (error) {
    showToast(`安装失败：${describeError(error)}`, 'error')
  } finally {
    board.busy = false
  }
}

export async function uninstallMic(): Promise<void> {
  if (!bridge) return
  board.busy = true
  try {
    await bridge.uninstallMic()
  } catch (error) {
    showToast(`卸载失败：${describeError(error)}`, 'error')
  } finally {
    board.busy = false
  }
}

export async function retryAfterConflict(): Promise<void> {
  if (!bridge) return
  try {
    await bridge.retryAfterConflict()
  } catch (error) {
    showToast(`重试失败：${describeError(error)}`, 'error')
  }
}
