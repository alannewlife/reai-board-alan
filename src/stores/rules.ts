import type { BoardMode } from '../device/types'
import { computed, reactive, ref, watch } from 'vue'
import { loadRules, saveRules } from '../device/ruleStore'
import { isConfigurationWindow } from '../device/window'
import {
  CHORD_MODES,
  KEY_DEFS,
  PROFILE_COLORS,
  appActionFor,
  appMustPress,
  canHold,
  canScopeKey,
  canTrigger,
  describeKey,
  describeTrigger,
  factoryDefaults,
  NOTHING,
  isOff,
  sameAction,
  sameBinding,
  sameKeys,
  type AppAction,
  type ChordRule,
  type ChordSetting,
  type InEffect,
  type KeyRule,
  type Profile,
  type ProfileColor,
} from '../device/protocol'
import { logError, logInfo } from '../log'
import { board, describeError, keepOnFactoryCode, showToast } from './board'

/**
 * The rules saved on this Mac: the default ones and every application profile.
 * This side adds, edits and removes them; Rust carries them out, composed the
 * same way (`src-tauri/src/profiles.rs`).
 *
 * The default rules (`defaults`) and the profiles are what is saved. `chords`
 * and `appKeys` are derived: the rules in effect for the profile the home page
 * is editing — the profile's own, each marked as such, over the default ones.
 */
export const chords = reactive({ all: [] as InEffect<ChordRule>[] })

/** The keys the app presses itself, and those still waiting for the keyboard. */
export const appKeys = reactive({
  all: [] as InEffect<KeyRule>[],
  /** Keys whose factory code could not be written yet; done as soon as the keyboard is read. */
  pending: [] as number[],
})

/** The default rules as saved: what every profile starts from. */
const defaults = reactive({ chords: [] as ChordRule[], keys: [] as KeyRule[] })

/** The application profiles as saved, in the order they were made. */
export const profiles = ref<Profile[]>([])

/** The profile the home page edits; `null` is the default rules. */
export const editingId = ref<string | null>(null)

export const editingProfile = computed(() => profiles.value.find((profile) => profile.id === editingId.value) ?? null)

/** What the home page calls what it is editing. */
export const editingName = computed(() => editingProfile.value?.name ?? '默认方案')

/** Whether the rules were read; until then it is not known which keys are already the app's. */
let rulesLoaded = false

/** Called once when the main window opens. */
export async function initRules() {
  const loaded = await loadRules()
  defaults.chords = loaded.chords
  defaults.keys = loaded.keys
  profiles.value = loaded.profiles
  editingId.value = loaded.editing
  appKeys.pending = loaded.pending
  rulesLoaded = true
  refresh()
  // Rust only reads the current shape, so an older file is written back at once.
  if (loaded.outdated) persist()
}

/** Whether `rule` is live where the dial is: a chord is one position's. A `null` filter is no filter. */
export function matchesMode(rule: ChordRule, mode: BoardMode | null): boolean {
  return !mode || rule.mode === mode
}

export function chordCount(mode: BoardMode | null): number {
  return chords.all.filter(rule => matchesMode(rule, mode)).length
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
  const write = () => saveRules({
    chords: defaults.chords,
    keys: defaults.keys,
    pending: appKeys.pending,
    profiles: profiles.value,
    editing: editingId.value,
  })
  saving = saving.then(write, write)
  return saving
}

// ----- what is in effect for the profile being edited ----------------------------

const asInherited = (inherited: boolean) => <T>(rule: T): InEffect<T> => ({ ...rule, inherited })

/** The id a chord had before it was a rule for each position: `tabs@CHAT` is the chord `tabs`. */
const rootId = (id: string) => id.split('@')[0]

/**
 * Whether the profile's own chord `mine` takes the place of the default one
 * `chord`: the same position — each position takes after its own — and the
 * same chord by id (the id it was split from counts) or by keys. One switched
 * off does too: that is what holds the default chord back. The same in Rust
 * (`profiles.rs`).
 */
function takesThePlaceOf(mine: ChordRule, chord: ChordRule): boolean {
  return mine.mode === chord.mode && (rootId(mine.id) === rootId(chord.id) || sameKeys(mine, chord))
}

/** Puts the rules in effect for the profile being edited into `chords` and `appKeys`. */
function refresh() {
  // The configuration window is told these by the main one; it saves nothing of its own.
  if (isConfigurationWindow) return
  const profile = editingProfile.value
  if (!profile) {
    chords.all = [...defaults.chords]
    appKeys.all = [...defaults.keys]
    return
  }
  const own = profile.keys
  chords.all = [
    // A chord switched off whose default chord is gone holds nothing back any more: it is not shown.
    ...profile.chords.filter((rule) => !isOff(rule.action) || defaults.chords.some((chord) => takesThePlaceOf(rule, chord))).map(asInherited(false)),
    ...defaults.chords.filter((chord) => !profile.chords.some((mine) => takesThePlaceOf(mine, chord))).map(asInherited(true)),
  ]
  appKeys.all = [
    ...own.map(asInherited(false)),
    ...defaults.keys.filter((rule) => !own.some((mine) => mine.index === rule.index && mine.mode === rule.mode)).map(asInherited(true)),
  ]
}

watch([() => defaults.chords, () => defaults.keys, profiles, editingId], refresh, { flush: 'sync' })

/**
 * Changes the chords or the keys of the profile `profile` — of the default
 * rules when it is `null`. Whether there was such a profile to change.
 */
function change(
  profile: string | null,
  patch: { chords?: (all: ChordRule[]) => ChordRule[]; keys?: (all: KeyRule[]) => KeyRule[] },
): boolean {
  if (profile === null) {
    if (patch.chords) defaults.chords = patch.chords(defaults.chords)
    if (patch.keys) defaults.keys = patch.keys(defaults.keys)
    return true
  }
  const before = profiles.value.find((other) => other.id === profile)
  if (!before) {
    showToast('这个方案已经删掉了，这次的修改没有保存。', 'error')
    return false
  }
  profiles.value = profiles.value.map((other) => other.id === profile
    ? { ...other, chords: patch.chords ? patch.chords(other.chords) : other.chords, keys: patch.keys ? patch.keys(other.keys) : other.keys }
    : other)
  return true
}

// ----- chords -----------------------------------------------------------------

const sortedHeld = (held: number[]): number[] => [...held].sort((a, b) => a - b)

/** Whether two rules are the same chord: the same keys doing the same thing. */
const sameChord = (a: ChordSetting, b: ChordSetting) => sameKeys(a, b) && sameAction(a.action, b.action)

/**
 * Saves the chord `after` for the dial positions it names and no others; each
 * position is saved on its own, the way a key is. `before` is the same chord
 * as it was, when one was being edited — and in the positions `after` does
 * not name, that chord goes: out of the default rules, or, in an application
 * profile where the default rules would bring it back, switched off there
 * until `restoreChord`. With no `after`, it is only taken away. Tells whether
 * anything was switched off.
 */
export function setChord(
  before: ChordSetting | null,
  after: (ChordSetting & { modes: BoardMode[] }) | null,
  profile: string | null,
): boolean {
  let switchedOff = false
  const saved = change(profile, {
    chords: (all) => {
      // The rules that held the chord as it was.
      const gone = before ? all.filter((rule) => sameChord(rule, before)) : []
      const goneIn = (mode: BoardMode) => gone.filter((rule) => rule.mode === mode)
      const wanted = (mode: BoardMode) => after !== null && after.modes.includes(mode)
      // The default rules have a chord these keys make in this position, and nothing of the profile's is left to take its place.
      const offIn = (mode: BoardMode) =>
        profile !== null &&
        before !== null &&
        !wanted(mode) &&
        defaults.chords.some(
          (chord) =>
            chord.mode === mode &&
            (sameKeys(chord, before) || goneIn(mode).some((rule) => rootId(rule.id) === rootId(chord.id))) &&
            !all.some((rule) => !gone.includes(rule) && takesThePlaceOf(rule, chord)),
        )
      const ruleOf = (setting: ChordSetting, mode: BoardMode, id: string): ChordRule => ({
        id, held: sortedHeld(setting.held), trigger: setting.trigger, action: setting.action, mode,
      })
      // Nothing doing in this position: what holds the default chord back.
      const offRule = (mode: BoardMode, id: string): ChordRule | null => {
        if (before === null) return null
        switchedOff = true
        return { ...ruleOf(before, mode, id), action: NOTHING }
      }
      // Each position ends up with the chord once, where what it replaces stood.
      const placed = new Set<BoardMode>()
      let next = all.flatMap((rule): ChordRule[] => {
        const { mode } = rule
        // Out: the chord as it was, and whatever else these keys do where they are saved now.
        const out = gone.includes(rule) || (after !== null && wanted(mode) && sameKeys(rule, after))
        if (!out) return [rule]
        // In its place: the chord saved — or, the chord as it was in a position it is left out of, nothing doing.
        const again = after !== null && wanted(mode)
          ? ruleOf(after, mode, rule.id)
          : gone.includes(rule) && offIn(mode)
            ? offRule(mode, rule.id)
            : null
        if (!again || placed.has(mode)) return []
        placed.add(mode)
        return [again]
      })
      for (const mode of CHORD_MODES) {
        if (placed.has(mode)) continue
        if (after !== null && wanted(mode)) {
          next = [...next, ruleOf(after, mode, newChordId())]
        } else if (goneIn(mode).length === 0 && offIn(mode)) {
          // The chord was inherited here: nothing of the profile's held it, so there was nothing to replace.
          const off = offRule(mode, newChordId())
          if (off) next = [...next, off]
        }
      }
      return next
    },
  })
  if (!saved) return false
  persist()
  if (after !== null) void givePendingFactoryCodes()
  return switchedOff
}

/**
 * Takes a profile's own say on these keys away, in every position: from there
 * on the chord follows the default rules again, whatever they say there.
 */
export function restoreChord(keys: Pick<ChordSetting, 'held' | 'trigger'>, profile: string): void {
  if (change(profile, { chords: (all) => all.filter((rule) => !sameKeys(rule, keys)) })) persist()
}

/** Whether the default rules have a chord made of these keys, in any position. */
export function defaultHasChord(keys: Pick<ChordSetting, 'held' | 'trigger'>): boolean {
  return defaults.chords.some((chord) => sameKeys(chord, keys))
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

function keyRuleInMode(index: number, mode?: BoardMode): InEffect<KeyRule> | undefined {
  return appKeys.all.find(rule => rule.index === index && rule.mode === mode)
}

export function hasDifferentKeyActions(index: number): boolean {
  if (!canScopeKey(index)) return false
  const first = keyRuleInMode(index, CHORD_MODES[0])?.action
  return CHORD_MODES.some(mode => !sameAction(first, keyRuleInMode(index, mode)?.action))
}

export function keyRuleFor(index: number, mode = board.mode): InEffect<KeyRule> | undefined {
  if (!canScopeKey(index)) return keyRuleInMode(index)
  if (mode) return keyRuleInMode(index, mode)
  // An unknown position can only use an action set identically in every position.
  if (!hasDifferentKeyActions(index)) return keyRuleInMode(index, CHORD_MODES[0])
}

export function keysFor(mode: BoardMode | null): InEffect<KeyRule>[] {
  return appKeys.all.filter(rule => keyRuleFor(rule.index, mode) === rule)
}

/** Whether the profile being edited sets this key itself, in the positions `mode` names (`null`: any of them). */
export function ownKeyRules(index: number, mode: BoardMode | null, keys: InEffect<KeyRule>[] = appKeys.all): InEffect<KeyRule>[] {
  const own = keys.filter(rule => rule.index === index && rule.inherited === false)
  return mode ? own.filter(rule => rule.mode === mode || rule.mode === undefined) : own
}

export function isBound(index: number): boolean {
  return describeKey(index, board.bindings[index], keysFor(board.mode)).bound
}

function modesToEdit(index: number, mode: BoardMode | null): (BoardMode | undefined)[] {
  if (!canScopeKey(index)) return [undefined]
  return mode ? [mode] : CHORD_MODES
}

/** Saves what a key does on its own; in a profile, from then on it is the profile's own setting. */
export async function saveAppKey(index: number, action: AppAction, mode: BoardMode | null, profile: string | null = null): Promise<void> {
  const modes = modesToEdit(index, mode)
  const saved = change(profile, { keys: (all) => [
    ...all.filter(rule => rule.index !== index || !modes.includes(rule.mode)),
    ...modes.map(mode => ({ index, action, mode })),
  ] })
  if (!saved) return
  persist()
  await giveKeyboardTheFactoryCode(index)
}

/** Takes a key back from the app: from now on what is on the keyboard is what it does. */
export function removeAppKey(index: number) {
  defaults.keys = defaults.keys.filter((rule) => rule.index !== index)
  forgetPending(index)
  persist()
}

/**
 * Removes mappings for one key in the requested scope and restores its
 * factory code on the keyboard when it is available.
 */
export async function restoreFactoryKey(index: number, mode: BoardMode | null): Promise<void> {
  const modes = modesToEdit(index, mode)
  defaults.keys = defaults.keys.filter(rule => rule.index !== index || !modes.includes(rule.mode))
  persist()
  await giveKeyboardTheFactoryCode(index)
}

/**
 * Takes a profile's own setting for a key away, in the positions `mode` names:
 * from there on the key follows the default rules again, whatever they say.
 */
export function restoreInheritedKey(index: number, mode: BoardMode | null, profile: string): void {
  const modes = modesToEdit(index, mode)
  if (change(profile, { keys: (all) => all.filter(rule => rule.index !== index || !modes.includes(rule.mode)) })) persist()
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
 * saved; it does nothing until the rules are read too. What is taken over goes
 * to the default rules, which every profile starts from.
 */
export function adoptKeyboardBindings(): void {
  if (!rulesLoaded) return
  const added: KeyRule[] = []
  for (const key of KEY_DEFS) {
    const index = key.index
    if (!appMustPress(index) || appKeys.pending.includes(index) || defaults.keys.some(rule => rule.index === index)) continue
    const binding = board.bindings[index]
    if (!binding || sameBinding(binding, factoryDefaults()[index])) continue
    const action = appActionFor(binding)
    if (action === null) continue
    added.push(...modesToEdit(index, null).map(mode => ({ index, action, mode })))
    rememberPending(index)
    logInfo(`“${key.name}”在键盘上存的是别的绑定，已改为由应用执行同样的动作`)
  }
  if (added.length === 0) return
  defaults.keys = [...defaults.keys, ...added]
  persist()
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

// ----- application profiles ------------------------------------------------------

/** The profile the home page edits from now on; `null` is the default rules. */
export function selectProfile(id: string | null) {
  editingId.value = id
  persist()
}

/**
 * The enabled profiles other than `id` that already have any of `apps`, and
 * which of them: an app can be in one enabled profile at a time, so these are
 * what it has to be taken out of first.
 */
export function ownersOf(apps: string[], id: string | null): Record<string, string[]> {
  const owners: Record<string, string[]> = {}
  for (const profile of profiles.value) {
    if (!profile.enabled || profile.id === id) continue
    const theirs = profile.apps.filter((app) => apps.includes(app))
    if (theirs.length > 0) owners[profile.id] = theirs
  }
  return owners
}

/**
 * Saves a profile, new or changed, in the place it had; `take` names, by
 * profile, the apps it takes from other profiles. With `select`, the home page
 * edits it from now on. One that has no color yet is given one, and keeps it:
 * what it is drawn in is not to change under the eye of whoever is looking.
 */
export async function saveProfile(profile: Profile, take: Record<string, string[]> = {}, select = false): Promise<void> {
  const saved = profile.color ? profile : { ...profile, color: freeProfileColor(profile.id) }
  profiles.value = profiles.value.map((other) => {
    const taken = take[other.id]
    return taken ? { ...other, apps: other.apps.filter((app) => !taken.includes(app)) } : other
  })
  const at = profiles.value.findIndex((other) => other.id === saved.id)
  if (at === -1) profiles.value = [...profiles.value, saved]
  else profiles.value[at] = { ...profiles.value[at], ...saved }
  if (select) editingId.value = saved.id
  persist()
  await flushRules()
}

/**
 * What `profile` is drawn in on the window. One that did not say has the
 * first color, in `PROFILE_COLORS`' order, that no profile before it has —
 * worked out the same way each time, so it holds until the profile is saved.
 */
export function profileColor(profile: Profile): ProfileColor {
  if (profile.color) return profile.color
  const taken = new Set<ProfileColor>()
  for (const other of profiles.value) {
    const color = other.color ?? PROFILE_COLORS.find((candidate) => !taken.has(candidate)) ?? PROFILE_COLORS[0]
    if (other.id === profile.id) return color
    taken.add(color)
  }
  return PROFILE_COLORS[0]
}

/** The first color no profile other than `id` is drawn in: what one that did not choose is given. */
export function freeProfileColor(id: string | null): ProfileColor {
  const taken = new Set(profiles.value.filter((other) => other.id !== id).map(profileColor))
  return PROFILE_COLORS.find((color) => !taken.has(color)) ?? PROFILE_COLORS[0]
}

/** Removes a profile and everything it set. The home page goes back to the default rules if it was editing it. */
export async function deleteProfile(id: string): Promise<void> {
  profiles.value = profiles.value.filter((other) => other.id !== id)
  if (editingId.value === id) editingId.value = null
  persist()
  await flushRules()
}
