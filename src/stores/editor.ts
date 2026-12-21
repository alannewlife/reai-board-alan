import { invoke, isTauri } from '@tauri-apps/api/core'
import { emitTo, listen } from '@tauri-apps/api/event'
import { computed, nextTick, ref, watch } from 'vue'
import { KEY_CLASS, NOTHING, appMustPress, canAppPress, factoryDefaults, keyName, sameBinding, type Profile } from '../device/protocol'
import type { BoardMode } from '../device/types'
import type { AppAction, ChordSetting, KeyBinding } from '../device/protocol'
import { CONFIGURATION, MAIN, isConfigurationWindow } from '../device/window'
import {
  board, describeError, pressNow, refreshAccess, requestAccess, saveBinding, showToast, tryChord,
} from './board'
import {
  appKeys, chords, deleteProfile, editingId, flushRules, newChordId, profiles, restoreChord, restoreFactoryKey,
  restoreInheritedKey, saveAppKey, saveProfile, setChord,
} from './rules'

export { isConfigurationWindow }

const native = isTauri()

/**
 * What is being edited. A key's settings and the chords are saved to one
 * profile — the one the home page was editing when the editor opened — or to
 * the default rules; that is fixed here, so switching apps (or the home page's
 * profile, which cannot be done while an editor is open) changes nothing about
 * where the changes go.
 */
type Editor =
  | { kind: 'binding'; index: number; profile: string | null }
  | { kind: 'chords'; profile: string | null }
  | { kind: 'profiles'; select: string | null; create: boolean }
export const editor = ref<Editor | null>(null)
export const openingEditor = ref(false)

/** The profile an open editor saves to; `null` is the default rules. */
export const editorProfileId = computed(() => (editor.value !== null && 'profile' in editor.value ? editor.value.profile : null))

/** That profile as saved, for its name and its color. */
export const editorProfile = computed(() => profiles.value.find((profile) => profile.id === editorProfileId.value) ?? null)

export const editorProfileName = computed(() => editorProfile.value?.name ?? null)

/** The settings of one key. The CHAT position is kept on the keyboard, the same for every profile. */
export function keyEditor(index: number): Editor {
  return { kind: 'binding', index, profile: canAppPress(index) ? editingId.value : null }
}

export function chordEditor(): Editor {
  return { kind: 'chords', profile: editingId.value }
}

/** The application profiles; `create` starts a new one straight away. */
export function profileEditor(create = false): Editor {
  return { kind: 'profiles', select: editingId.value, create }
}

type Entry =
  | { kind: 'save-app-key'; mode: BoardMode | null; index: number; action: AppAction; profile: string | null }
  | { kind: 'save-board-key'; index: number; binding: KeyBinding }
  | { kind: 'disable-key'; mode: BoardMode | null; index: number; profile: string | null }
  | { kind: 'restore-key'; mode: BoardMode | null; index: number }
  | { kind: 'restore-inherited'; mode: BoardMode | null; index: number; profile: string }
  | { kind: 'test-key'; action: AppAction }
  /**
   * A chord for the dial positions `after.modes` names, and no others; `before`
   * is the same chord as it was, when one was being edited (`setChord`). With
   * no `after` it is only taken away.
   */
  | { kind: 'set-chord'; before: ChordSetting | null; after: (ChordSetting & { modes: BoardMode[] }) | null; profile: string | null }
  | { kind: 'restore-chord'; keys: Pick<ChordSetting, 'held' | 'trigger'>; profile: string }
  | { kind: 'test-chord'; held: number[]; trigger: number; profile: string | null }
  | { kind: 'save-profile'; profile: Profile; take: Record<string, string[]>; select: boolean }
  | { kind: 'delete-profile'; id: string }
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
    profiles: profiles.value,
    editingId: editingId.value,
  }
}

type State = ReturnType<typeof editorState>
type Request = { session: string; id: number; entry: Entry }
/** `value` is what the entry gave back, for the few that say more than that they went. */
type Reply = { session: string; id: number; ok: boolean; error?: string; value?: unknown }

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
        reply.value = await applyEntry(entry)
        reply.ok = true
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
      // Set before the rules: with each, the rules in effect are worked out anew from what there is.
      profiles.value = state.profiles
      editingId.value = state.editingId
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

/**
 * Carries an entry out in the main window — from a configuration window by
 * way of it, with the state published as it goes — and gives back what the
 * entry has to say, `true` for most; `false` when it did not go, which is
 * said in a toast as well.
 */
export async function editorEntry<T = true>(entry: Entry): Promise<T | false> {
  try {
    if (!isConfigurationWindow) return (await applyEntry(entry)) as T
    const id = ++sequence
    let timer: ReturnType<typeof setTimeout> | undefined
    try {
      const reply = await new Promise<Reply>((resolve, reject) => {
        pending.set(id, resolve)
        timer = setTimeout(() => reject(new Error('设置窗口与主窗口通信超时')), 30_000)
        void emitTo(MAIN, 'configuration-entry', { session: childSession, id, entry }).catch(reject)
      })
      if (reply.error) throw new Error(reply.error)
      return reply.ok ? (reply.value as T) : false
    } finally {
      clearTimeout(timer)
      pending.delete(id)
    }
  } catch (error) {
    showToast(`操作失败：${describeError(error)}`, 'error')
    return false
  }
}

async function applyEntry(entry: Entry): Promise<unknown> {
  switch (entry.kind) {
    case 'save-app-key':
      await saveAppKey(entry.index, entry.action, entry.mode, entry.profile)
      break
    case 'save-board-key':
      return saveBinding(entry.index, entry.binding)
    case 'disable-key': {
      if (appMustPress(entry.index)) {
        await saveAppKey(entry.index, NOTHING, entry.mode, entry.profile)
        await flushRules()
      } else {
        const current = board.bindings[entry.index]
        const alreadySilent = current && (current.keyClass === KEY_CLASS.DISABLE || sameBinding(current, factoryDefaults()[entry.index]))
        if (!alreadySilent && !(await saveBinding(entry.index, { keyClass: KEY_CLASS.DISABLE, keyValue: 0 }))) return false
      }
      showToast('已设为无功能', 'info')
      return true
    }
    case 'restore-key': {
      const current = board.bindings[entry.index]
      const alreadyFactory = current && sameBinding(current, factoryDefaults()[entry.index])
      await restoreFactoryKey(entry.index, entry.mode)
      if (alreadyFactory && board.connection) {
        const scope = entry.mode ? `（${entry.mode}）` : ''
        showToast(`“${keyName(entry.index)}”${scope}已恢复出厂功能`, 'info')
      }
      break
    }
    case 'restore-inherited':
      await restoreInheritedKey(entry.index, entry.mode, entry.profile)
      break
    case 'set-chord': {
      const switchedOff = setChord(entry.before, entry.after, entry.profile)
      await flushRules()
      return { switchedOff }
    }
    case 'restore-chord':
      restoreChord(entry.keys, entry.profile)
      break
    case 'test-key':
      await pressNow(entry.action)
      return true
    case 'test-chord':
      await tryChord(entry.held, entry.trigger, entry.profile)
      return true
    case 'save-profile':
      await saveProfile(entry.profile, entry.take, entry.select)
      return true
    case 'delete-profile':
      await deleteProfile(entry.id)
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
