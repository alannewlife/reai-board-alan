import type { BoardMode } from '../device/types'
import { computed, reactive } from 'vue'
import { loadRules, saveRules } from '../device/ruleStore'
import {
  CHORD_MODES,
  KEY_DEFS,
  appActionFor,
  appMustPress,
  canHold,
  canScopeKey,
  canTrigger,
  describeKey,
  describeTrigger,
  factoryDefaults,
  sameBinding,
  type AppAction,
  type ChordRule,
  type KeyRule,
} from '../device/protocol'
import { logError, logInfo } from '../log'
import { board, describeError, keepOnFactoryCode, showToast } from './board'

/**
 * The rules saved on this Mac: the chords, and the single keys the app
 * presses. This side adds, edits and removes them; Rust carries them out.
 */
export const chords = reactive({
  all: [] as ChordRule[],
})

/** A null filter shows the full list until the dial position is known. */
export function matchesMode(rule: ChordRule, mode: BoardMode | null): boolean {
  return !mode || !rule.modes || rule.modes.includes(mode)
}

export function chordCount(mode: BoardMode | null): number {
  return chords.all.filter(rule => matchesMode(rule, mode)).length
}

/** The keys the app presses itself, and those still waiting for the keyboard. */
export const appKeys = reactive({
  all: [] as KeyRule[],
  /** Keys whose factory code could not be written yet; done as soon as the keyboard is read. */
  pending: [] as number[],
})

/** Whether the rules were read; until then it is not known which keys are already the app's. */
let rulesLoaded = false

/** Called once when the window opens. */
export async function initRules() {
  const loaded = await loadRules()
  chords.all = loaded.chords
  appKeys.all = loaded.keys
  appKeys.pending = loaded.pending
  rulesLoaded = true
  // Rust only reads the current shape, so an older file is written back at once.
  if (loaded.outdated) persist()
}

export function newChordId(): string {
  return typeof crypto !== 'undefined' && 'randomUUID' in crypto
    ? crypto.randomUUID()
    : `${Date.now()}-${Math.random().toString(16).slice(2)}`
}

let saveTimer: ReturnType<typeof setTimeout> | undefined
let saving: Promise<void> = Promise.resolve()

/** Writes the rules shortly after the last change, so a quick run of edits is one write. */
function persist() {
  clearTimeout(saveTimer)
  saveTimer = setTimeout(() => {
    void flushRules().catch((error) => logError('无法保存规则', error))
  }, 150)
}

export function flushRules(): Promise<void> {
  clearTimeout(saveTimer)
  saveTimer = undefined
  const write = () => saveRules({ chords: chords.all, keys: appKeys.all, pending: appKeys.pending })
  saving = saving.then(write, write)
  return saving
}

// ----- chords -----------------------------------------------------------------

/**
 * Adds a rule, or replaces the one with the same id. A key it holds may have
 * to be the app's from now on, so the keyboard is looked at straight away.
 */
export function saveChord(rule: ChordRule) {
  const stored = { ...rule, held: [...rule.held].sort((a, b) => a - b) }
  const index = chords.all.findIndex((other) => other.id === rule.id)
  if (index === -1) chords.all.push(stored)
  else chords.all[index] = stored
  persist()
  void givePendingFactoryCodes()
}

export function removeChord(id: string) {
  chords.all = chords.all.filter((other) => other.id !== id)
  persist()
}

/**
 * What the person is holding right now: the keys that were down before the
 * last one pressed, and that last key. Only a preview.
 */
export const liveChord = computed(() => {
  const pressed = board.pressed
  if (pressed.length < 2 || !pressed.every(canTrigger)) return null
  const trigger = pressed[pressed.length - 1]
  const held = pressed.slice(0, -1)
  return held.every(canHold) ? describeTrigger(held, trigger) : null
})

// ----- keys the app presses -----------------------------------------------------

function keyRuleInMode(index: number, mode?: BoardMode): KeyRule | undefined {
  return appKeys.all.find(rule => rule.index === index && rule.mode === mode)
}

function sameAction(a: AppAction | undefined, b: AppAction | undefined): boolean {
  if (a?.kind !== b?.kind) return false
  if (a?.kind === 'shortcut' && b?.kind === 'shortcut') return a.mods === b.mods && a.usage === b.usage
  if (a?.kind === 'media' && b?.kind === 'media') return a.usage === b.usage
  return true
}

export function hasDifferentKeyActions(index: number): boolean {
  if (!canScopeKey(index)) return false
  const first = keyRuleInMode(index, CHORD_MODES[0])?.action
  return CHORD_MODES.some(mode => !sameAction(first, keyRuleInMode(index, mode)?.action))
}

export function keyRuleFor(index: number, mode = board.mode): KeyRule | undefined {
  if (!canScopeKey(index)) return keyRuleInMode(index)
  if (mode) return keyRuleInMode(index, mode)
  // An unknown position can only use an action set identically in every position.
  if (!hasDifferentKeyActions(index)) return keyRuleInMode(index, CHORD_MODES[0])
}

export function keysFor(mode: BoardMode | null): KeyRule[] {
  return appKeys.all.filter(rule => keyRuleFor(rule.index, mode) === rule)
}

export function isBound(index: number): boolean {
  return describeKey(index, board.bindings[index], keysFor(board.mode)).bound
}

function modesToEdit(index: number, mode: BoardMode | null): (BoardMode | undefined)[] {
  if (!canScopeKey(index)) return [undefined]
  return mode ? [mode] : CHORD_MODES
}

export async function saveAppKey(index: number, action: AppAction, mode: BoardMode | null): Promise<void> {
  const modes = modesToEdit(index, mode)
  appKeys.all = [
    ...appKeys.all.filter(rule => rule.index !== index || !modes.includes(rule.mode)),
    ...modes.map(mode => ({ index, action, mode })),
  ]
  persist()
  await giveKeyboardTheFactoryCode(index)
}

/** Takes a key back from the app: from now on what is on the keyboard is what it does. */
export function removeAppKey(index: number) {
  appKeys.all = appKeys.all.filter((rule) => rule.index !== index)
  forgetPending(index)
  persist()
}

/**
 * Removes mappings for one key in the requested scope and restores its
 * factory code on the keyboard when it is available.
 */
export async function restoreFactoryKey(index: number, mode: BoardMode | null): Promise<void> {
  const modes = modesToEdit(index, mode)
  appKeys.all = appKeys.all.filter(rule => rule.index !== index || !modes.includes(rule.mode))
  persist()
  await giveKeyboardTheFactoryCode(index)
}

/** Called whenever the keyboard's keys were read: gives it the factory codes still owed. */
export async function givePendingFactoryCodes(): Promise<void> {
  adoptKeyboardBindings()
  for (const index of [...appKeys.pending]) await giveKeyboardTheFactoryCode(index)
}

/**
 * A key the app presses (`appMustPress`: every key it can) but still carries a
 * plain binding on the keyboard — written when such keys were left to the
 * keyboard, or by another app — is taken over: the same thing as a rule of the
 * app's, and its factory code back on the keyboard, so the app sees it.
 * Called whenever the keyboard's keys were read and whenever a chord is
 * saved; it does nothing until the rules are read too.
 */
export function adoptKeyboardBindings(): void {
  if (!rulesLoaded) return
  let adopted = false
  for (const key of KEY_DEFS) {
    const index = key.index
    if (!appMustPress(index) || appKeys.pending.includes(index) || appKeys.all.some(rule => rule.index === index)) continue
    const binding = board.bindings[index]
    if (!binding || sameBinding(binding, factoryDefaults()[index])) continue
    const action = appActionFor(binding)
    if (action === null) continue
    appKeys.all.push(...modesToEdit(index, null).map(mode => ({ index, action, mode })))
    rememberPending(index)
    adopted = true
    logInfo(`“${key.name}”在键盘上存的是别的绑定，已改为由应用执行同样的动作`)
  }
  if (adopted) persist()
}

function rememberPending(index: number) {
  if (appKeys.pending.includes(index)) return
  appKeys.pending = [...appKeys.pending, index]
  persist()
}

function forgetPending(index: number) {
  if (!appKeys.pending.includes(index)) return
  appKeys.pending = appKeys.pending.filter((other) => other !== index)
  persist()
}

/**
 * Factory codes go to the keyboard one write at a time. Each write brings the
 * keyboard's keys in afresh, and that is what asks for the next round of
 * writes, so rounds would overlap — writing one key several times over, and
 * two writers reading and writing the same keys could undo each other's
 * change. A call waits for its turn and looks at the keyboard again then.
 */
let giving: Promise<void> = Promise.resolve()

function oneAtATime(work: () => Promise<void>): Promise<void> {
  const turn = giving.then(work, work)
  giving = turn.catch(() => {})
  return turn
}

/**
 * The keyboard keeps a key the app presses on its factory code — the system
 * ignores that code, and the app sees the key — and that is also where
 * "恢复出厂" puts a key. If the keyboard is not there to take it, the key is
 * remembered until it is.
 */
function giveKeyboardTheFactoryCode(index: number): Promise<void> {
  return oneAtATime(async () => {
    const name = KEY_DEFS[index].name
    const onKeyboard = board.bindings[index]
    if (onKeyboard && sameBinding(onKeyboard, factoryDefaults()[index])) {
      forgetPending(index)
      return
    }
    if (!board.connection) {
      rememberPending(index)
      showToast(`键盘没连上；连上后会自动把“${name}”改回出厂设置`, 'info', 4000)
      return
    }
    board.busy = true
    try {
      await keepOnFactoryCode(index)
      forgetPending(index)
      showToast(`键盘上的“${name}”已改回出厂设置`, 'info', 4000)
    } catch (error) {
      rememberPending(index)
      showToast(`键盘上的“${name}”还没改回出厂设置，等键盘连上会自动改。${describeError(error)}`, 'error')
    } finally {
      board.busy = false
    }
  })
}
