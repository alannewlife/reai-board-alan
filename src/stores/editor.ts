import { invoke, isTauri } from '@tauri-apps/api/core'
import { emitTo, listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { nextTick, ref, watch } from 'vue'
import { KEY_CLASS, NOTHING, appMustPress, factoryDefaults, keyName, sameBinding } from '../device/protocol'
import type { BoardMode } from '../device/types'
import type { AppAction, ChordRule, KeyBinding } from '../device/protocol'
import {
  board, describeError, pressNow, refreshAccess, requestAccess, saveBinding, showToast, tryChord,
} from './board'
import { appKeys, chords, flushRules, newChordId, removeChord, restoreFactoryKey, saveAppKey, saveChord } from './rules'

const MAIN = 'main'
const CONFIGURATION = 'configuration'
const native = isTauri()
export const isConfigurationWindow = native && getCurrentWindow().label === CONFIGURATION

type Editor = { kind: 'binding'; index: number } | { kind: 'chords' }
export const editor = ref<Editor | null>(null)
export const openingEditor = ref(false)

type Entry =
  | { kind: 'save-app-key'; mode: BoardMode | null; index: number; action: AppAction }
  | { kind: 'save-board-key'; index: number; binding: KeyBinding }
  | { kind: 'disable-key'; mode: BoardMode | null; index: number }
  | { kind: 'restore-key'; mode: BoardMode | null | 'all'; index: number }
  | { kind: 'test-key'; action: AppAction }
  | { kind: 'save-chord'; rule: ChordRule }
  | { kind: 'remove-chord'; id: string }
  | { kind: 'test-chord'; held: number[]; trigger: number }
  | { kind: 'refresh-access' }
  | { kind: 'request-access' }

function editorState() {
  return {
    editor: openingEditor.value ? null : editor.value,
    bindings: board.bindings,
    pressed: board.pressed,
    mode: board.mode,
    connection: board.connection,
    conflict: board.conflict,
    access: board.access,
    appPath: board.appPath,
    busy: board.busy,
    toast: board.toast,
    chords: chords.all,
    keys: appKeys.all,
    pending: appKeys.pending,
  }
}

type State = ReturnType<typeof editorState>
type Request = { session: string; id: number; entry: Entry }
type Reply = { session: string; id: number; ok: boolean; error?: string }

let hostReady: Promise<unknown> = Promise.resolve()
let session: string | null = null
let opener: HTMLElement | null = null

function releaseEditor() {
  editor.value = null
  board.selectedKey = null
  openingEditor.value = false
  const target = opener
  opener = null
  void nextTick(() => target?.focus({ preventScroll: true }))
}

export function startEditorHost(rulesReady: Promise<void>) {
  if (!native) {
    hostReady = rulesReady
    return
  }
  let publishing = Promise.resolve()
  const publish = () => {
    if (!session) return
    const recipient = session
    const state = JSON.parse(JSON.stringify(editorState())) as State
    // A short knob turn must reach the recorder in the same order as its release.
    publishing = publishing.then(async () => {
      if (session === recipient) await emitTo(CONFIGURATION, 'configuration-state', { session: recipient, state })
    }).catch(() => {})
  }
  watch(editorState, publish, { deep: true, flush: 'sync' })
  hostReady = Promise.all([
    rulesReady,
    listen<string>('configuration-ready', ({ payload }) => {
      session = payload
      publish()
    }),
    listen('configuration-closed', releaseEditor),
    listen<Request>('configuration-entry', async ({ payload }) => {
      if (!editor.value || payload.session !== session) return
      const { id, entry } = payload
      const reply: Reply = { session, id, ok: false }
      try {
        reply.ok = await applyEntry(entry)
      } catch (error) {
        reply.error = describeError(error)
      }
      await publishing
      if (session === reply.session) await emitTo(CONFIGURATION, 'configuration-reply', reply)
    }),
  ])
}

export async function openEditor(target: Editor, button?: EventTarget | null) {
  if (editor.value || openingEditor.value) return
  const targetElement = button ?? document.activeElement
  opener = targetElement instanceof HTMLElement ? targetElement : null
  openingEditor.value = true
  try {
    await hostReady
    editor.value = target
    board.selectedKey = target.kind === 'binding' ? target.index : null
    if (native) await invoke('open_configuration', { kind: target.kind })
  } catch (error) {
    releaseEditor()
    showToast(`打不开设置：${describeError(error)}`, 'error')
  } finally {
    openingEditor.value = false
  }
}

export function closeEditor() {
  if (!isConfigurationWindow) {
    releaseEditor()
    return
  }
  void invoke('close_configuration').catch((error) => {
    showToast(`关闭设置失败：${describeError(error)}`, 'error')
  })
}

const childSession = isConfigurationWindow ? newChordId() : ''
const pending = new Map<number, (reply: Reply) => void>()
let sequence = 0

export async function connectEditor() {
  await Promise.all([
    listen<{ session: string; state: State }>('configuration-state', ({ payload }) => {
      if (payload.session !== childSession) return
      const { state } = payload
      Object.assign(board, {
        bindings: state.bindings, pressed: state.pressed, mode: state.mode,
        connection: state.connection, conflict: state.conflict, access: state.access, appPath: state.appPath,
        busy: state.busy, toast: state.toast,
      })
      chords.all = state.chords
      appKeys.all = state.keys
      appKeys.pending = state.pending
      editor.value = state.editor
    }),
    listen<Reply>('configuration-reply', ({ payload }) => {
      if (payload.session === childSession) pending.get(payload.id)?.(payload)
    }),
  ])
  await emitTo(MAIN, 'configuration-ready', childSession)
  window.addEventListener('focus', () => void editorEntry({ kind: 'refresh-access' }))
  void editorEntry({ kind: 'refresh-access' })
}

export async function editorEntry(entry: Entry): Promise<boolean> {
  try {
    if (!isConfigurationWindow) return await applyEntry(entry)
    const id = ++sequence
    let timer: ReturnType<typeof setTimeout> | undefined
    try {
      const reply = await new Promise<Reply>((resolve, reject) => {
        pending.set(id, resolve)
        timer = setTimeout(() => reject(new Error('设置窗口与主窗口通信超时')), 30_000)
        void emitTo(MAIN, 'configuration-entry', { session: childSession, id, entry }).catch(reject)
      })
      if (reply.error) throw new Error(reply.error)
      return reply.ok
    } finally {
      clearTimeout(timer)
      pending.delete(id)
    }
  } catch (error) {
    showToast(`操作失败：${describeError(error)}`, 'error')
    return false
  }
}

async function applyEntry(entry: Entry): Promise<boolean> {
  switch (entry.kind) {
    case 'save-app-key':
      await saveAppKey(entry.index, entry.action, entry.mode)
      break
    case 'save-board-key':
      return saveBinding(entry.index, entry.binding)
    case 'disable-key': {
      if (appMustPress(entry.index)) {
        await saveAppKey(entry.index, NOTHING, entry.mode)
        await flushRules()
      } else {
        const current = board.bindings[entry.index]
        const alreadySilent = current && (current.keyClass === KEY_CLASS.DISABLE || sameBinding(current, factoryDefaults()[entry.index]))
        if (!alreadySilent && !(await saveBinding(entry.index, { keyClass: KEY_CLASS.DISABLE, keyValue: 0 }))) return false
      }
      showToast('已改为不映射', 'info')
      return true
    }
    case 'restore-key': {
      const current = board.bindings[entry.index]
      const alreadyFactory = current && sameBinding(current, factoryDefaults()[entry.index])
      await restoreFactoryKey(entry.index, entry.mode)
      if (alreadyFactory && board.connection) {
        const message = entry.mode === 'all' ? '已恢复出厂设置' : '已移除所选范围的映射'
        showToast(`“${keyName(entry.index)}”${message}`, 'info')
      }
      break
    }
    case 'save-chord':
      saveChord(entry.rule)
      break
    case 'remove-chord':
      removeChord(entry.id)
      break
    case 'test-key':
      await pressNow(entry.action)
      return true
    case 'test-chord':
      await tryChord(entry.held, entry.trigger)
      return true
    case 'request-access':
      await requestAccess()
      return true
    case 'refresh-access':
      await refreshAccess()
      return true
  }
  await flushRules()
  return true
}
