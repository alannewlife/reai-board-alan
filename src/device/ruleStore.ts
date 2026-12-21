/**
 * Where the rules are kept on this Mac — the chords, the single keys the app
 * presses and the application profiles: a JSON file in the app's config folder
 * under Tauri, `localStorage` in a plain browser (the mock device). The Rust
 * side reads the same file, because it is what carries the rules out.
 */

import type { BoardMode } from './types'
import { invoke, isTauri } from '@tauri-apps/api/core'
import {
  CHORD_MAX_HELD,
  CHORD_MODES,
  KEY_CLASS,
  canAppPress,
  canHold,
  canScopeKey,
  canTrigger,
  isOff,
  isProfileColor,
  isScrollDirection,
  isScrollSpeed,
  isScrollTarget,
  mediaAction,
  shortcutAction,
  shortcutIsComplete,
  type AppAction,
  type ChordRule,
  type KeyRule,
  type Profile,
} from './protocol'

const BROWSER_KEY = 'reai-board-alan:chords'
/**
 * The file is in version 5 since every chord had a rule for each dial
 * position. One from before is read all the same — a chord for several
 * positions becomes one rule for each — and written back in the current shape.
 */
const FORMAT_VERSION = 5

interface Stored {
  version?: unknown
  chords?: unknown
  keys?: unknown
  pending?: unknown
  profiles?: unknown
  /** The profile the home page was editing. */
  editing?: unknown
}

/** What the file holds, once read. */
export interface RuleSet {
  chords: ChordRule[]
  keys: KeyRule[]
  /** Keys whose factory code the keyboard still has to be given. */
  pending: number[]
  /** The application profiles; empty the first time. */
  profiles: Profile[]
  /** The profile the home page edits; `null` is the default rules. */
  editing: string | null
  /** The file was of an older shape: write it back in the current one. */
  outdated: boolean
}

const EMPTY: RuleSet = { chords: [], keys: [], pending: [], profiles: [], editing: null, outdated: false }

/** Every modifier the app can press: the eight HID bits and `fn`. */
const MOD_MAX = 0x1ff

const isWhole = (value: unknown, min: number, max: number): value is number =>
  typeof value === 'number' && Number.isInteger(value) && value >= min && value <= max

function validAction(value: unknown): value is AppAction {
  if (!value || typeof value !== 'object') return false
  const action = value as Record<string, unknown>
  if (action.kind === 'nothing') return true
  if (action.kind === 'shortcut') {
    return isWhole(action.mods, 0, MOD_MAX) && isWhole(action.usage, 0, 0xff) && shortcutIsComplete(action.mods, action.usage)
  }
  if (action.kind === 'hold_selection' || action.kind === 'toggle_selection') return true
  if (action.kind === 'media') return isWhole(action.usage, 1, 0xffff)
  if (action.kind === 'scroll') return isScrollDirection(action.direction) && isScrollTarget(action.target) && isScrollSpeed(action.speed)
  return false
}

/**
 * An action saved before they could carry `fn` was a keyboard binding (class
 * and value). It stands for the same key, so it is read as that.
 */
function upgradedAction(value: unknown): AppAction | null {
  if (validAction(value)) return value
  if (!value || typeof value !== 'object' || !('keyClass' in value)) return null
  const { keyClass, keyValue } = value as { keyClass: unknown; keyValue: unknown }
  if (typeof keyValue !== 'number' || !Number.isInteger(keyValue)) return null
  if (keyClass === KEY_CLASS.KEYBOARD && keyValue & 0xff) return shortcutAction((keyValue >> 8) & 0xff, keyValue & 0xff)
  if (keyClass === KEY_CLASS.MEDIA && keyValue !== 0) return mediaAction(keyValue)
  return null
}

const isMode = (mode: unknown): mode is BoardMode => typeof mode === 'string' && CHORD_MODES.includes(mode as BoardMode)

/**
 * The dial positions a saved chord is live in: `mode`, the one position files
 * have named since version 5; before that `modes`, the positions it was live
 * in, or `null` for every one. None, when what was said is no position.
 */
function positionsOf(mode: unknown, modes: unknown): BoardMode[] {
  if (mode !== undefined) return isMode(mode) ? [mode] : []
  if (modes == null) return [...CHORD_MODES]
  // A list with a position nobody knows in it, or none at all, is no chord.
  if (!Array.isArray(modes) || modes.length === 0 || !modes.every(isMode)) return []
  // In the dial's order, whatever order they were said in.
  return CHORD_MODES.filter((position) => (modes as BoardMode[]).includes(position))
}

/**
 * What still looks like a chord in what was saved, so a damaged file cannot
 * break the window: one rule for each dial position it is live in. A chord for
 * one position keeps its id, so a profile's chord of a default one's id still
 * takes its place there; one for several is given `id@position` each — the
 * way Rust reads it too (`rules.rs`).
 */
function validChord(value: unknown): ChordRule[] {
  if (!value || typeof value !== 'object') return []
  const { id, held, trigger, action, mode, modes } = value as Record<string, unknown>
  const positions = positionsOf(mode, modes)
  if (
    typeof id !== 'string' ||
    id === '' ||
    positions.length === 0 ||
    !Array.isArray(held) ||
    held.length === 0 ||
    held.length > CHORD_MAX_HELD ||
    !held.every((index) => isWhole(index, 0, 11) && canHold(index)) ||
    !isWhole(trigger, 0, 11) ||
    !canTrigger(trigger)
  ) {
    return []
  }
  const upgraded = upgradedAction(action)
  if (!upgraded) return []
  if (upgraded.kind === 'hold_selection' && !canHold(trigger)) return []
  const sorted = [...held].sort((a, b) => a - b)
  // One position, or one of several: each is a rule of its own.
  return positions.map((position) => ({
    id: positions.length === 1 ? id : `${id}@${position}`,
    held: sorted,
    trigger,
    action: upgraded,
    mode: position,
  }))
}

function validKeyRule(value: unknown): KeyRule | null {
  if (!value || typeof value !== 'object') return null
  const { index, action, mode } = value as Record<string, unknown>
  if (!isWhole(index, 0, 11) || !canAppPress(index)) return null
  const upgraded = upgradedAction(action)
  if (upgraded?.kind === 'hold_selection' && !canHold(index)) return null
  if (mode != null && !isMode(mode)) return null
  return upgraded ? { index, action: upgraded, mode: (mode ?? undefined) as BoardMode | undefined } : null
}

/** The chords that can still be told apart, each once; the later one wins. */
function validChords(value: unknown): ChordRule[] {
  const chords: ChordRule[] = []
  for (const saved of Array.isArray(value) ? value : []) {
    for (const rule of validChord(saved)) {
      const at = chords.findIndex((other) => other.id === rule.id && other.mode === rule.mode)
      if (at === -1) chords.push(rule)
      else chords[at] = rule
    }
  }
  return chords
}

/**
 * The keys as they are used now: one setting per key and dial position. A
 * rule from before positions existed, for a key that has them, only applied
 * where the key had no other — in a file of its own age it becomes one for
 * each of those positions; in a current one it is dropped, since no window
 * writes such a rule any more.
 */
function validKeys(value: unknown, current: boolean): KeyRule[] {
  const saved: KeyRule[] = []
  for (const item of Array.isArray(value) ? value : []) {
    const rule = validKeyRule(item)
    if (!rule) continue
    const at = saved.findIndex((other) => other.index === rule.index && other.mode === rule.mode)
    if (at === -1) saved.push(rule)
    else saved[at] = rule
  }
  return saved.flatMap((rule) => {
    if (!canScopeKey(rule.index) || rule.mode !== undefined) return [rule]
    if (current) return []
    return CHORD_MODES.filter((mode) => !saved.some((other) => other.index === rule.index && other.mode === mode)).map(
      (mode) => ({ ...rule, mode }),
    )
  })
}

function validProfile(value: unknown, ids: Set<string>): Profile | null {
  if (!value || typeof value !== 'object') return null
  const { id, name, apps, enabled, color, chords, keys } = value as Record<string, unknown>
  if (typeof id !== 'string' || id.trim() === '' || ids.has(id)) return null
  ids.add(id)
  return {
    id,
    name: typeof name === 'string' && name.trim() !== '' ? name : id,
    apps: [...new Set((Array.isArray(apps) ? apps : []).filter((app): app is string => typeof app === 'string' && app !== ''))],
    enabled: enabled !== false,
    // A color the window does not know is as good as none: one is given.
    ...(isProfileColor(color) ? { color } : {}),
    chords: validChords(chords),
    keys: validKeys(keys, true),
  }
}

/** Every rule and profile saved on this Mac; empty the first time. */
export async function loadRules(): Promise<RuleSet> {
  let text: string | null
  try {
    text = isTauri() ? await invoke<string>('load_chords') : localStorage.getItem(BROWSER_KEY)
  } catch (error) {
    console.error('无法读取规则', error)
    return EMPTY
  }
  if (!text) return EMPTY
  try {
    const stored = JSON.parse(text) as Stored
    const current = stored.version === FORMAT_VERSION
    const profiles = (Array.isArray(stored.profiles) ? stored.profiles : [])
      .map((saved) => validProfile(saved, new Set()))
      .filter((profile): profile is Profile => profile !== null)
    const editing = profiles.some((profile) => profile.id === stored.editing) ? (stored.editing as string) : null
    return {
      // A chord that does nothing is no chord in the default rules; only a profile can switch one off.
      chords: validChords(stored.chords).filter((rule) => !isOff(rule.action)),
      keys: validKeys(stored.keys, current),
      pending: (Array.isArray(stored.pending) ? stored.pending : []).filter(
        (index): index is number => isWhole(index, 0, 11),
      ),
      profiles,
      editing,
      outdated: stored.version !== FORMAT_VERSION,
    }
  } catch {
    console.error('规则文件不是有效的 JSON，已忽略')
    return EMPTY
  }
}

export async function saveRules(rules: Omit<RuleSet, 'outdated'>): Promise<void> {
  const stored: Stored = { version: FORMAT_VERSION, chords: rules.chords, keys: rules.keys }
  // Only once there is something to say; empty lists would only be noise in the file.
  if (rules.pending.length > 0) stored.pending = rules.pending
  if (rules.profiles.length > 0) stored.profiles = rules.profiles
  if (rules.editing !== null) stored.editing = rules.editing
  const text = JSON.stringify(stored, null, 2)
  if (isTauri()) await invoke('save_chords', { contents: text })
  else localStorage.setItem(BROWSER_KEY, text)
}
