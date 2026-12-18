/**
 * Where the rules are kept on this Mac — the chords and the single keys the
 * app presses: a JSON file in the app's config folder under Tauri,
 * `localStorage` in a plain browser (the mock device). The Rust side reads
 * the same file, because it is what carries the rules out.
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
  mediaAction,
  shortcutAction,
  shortcutIsComplete,
  type AppAction,
  type ChordRule,
  type KeyRule,
} from './protocol'

const BROWSER_KEY = 'reai-board-alan:chords'
const FORMAT_VERSION = 3

interface Stored {
  version?: unknown
  chords?: unknown
  keys?: unknown
  pending?: unknown
}

/** What the file holds, once read. */
export interface RuleSet {
  chords: ChordRule[]
  keys: KeyRule[]
  /** Keys whose factory code the keyboard still has to be given. */
  pending: number[]
  /** The file was of an older shape: write it back in the current one. */
  outdated: boolean
}

const EMPTY: RuleSet = { chords: [], keys: [], pending: [], outdated: false }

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

const validModes = (modes: unknown): modes is ChordRule['modes'] =>
  modes === null || (Array.isArray(modes) && modes.length > 0 && modes.every((mode) => CHORD_MODES.includes(mode)))

/** Keeps only what still looks like a chord, so a damaged file cannot break the window. */
function validChord(value: unknown): ChordRule | null {
  if (!value || typeof value !== 'object') return null
  const { id, held, trigger, action, modes } = value as Record<string, unknown>
  if (
    typeof id !== 'string' ||
    !Array.isArray(held) ||
    held.length === 0 ||
    held.length > CHORD_MAX_HELD ||
    !held.every((index) => isWhole(index, 0, 11) && canHold(index)) ||
    !isWhole(trigger, 0, 11) ||
    !canTrigger(trigger) ||
    !validModes(modes)
  ) {
    return null
  }
  const upgraded = upgradedAction(action)
  if (upgraded?.kind === 'hold_selection' && !canHold(trigger)) return null
  return upgraded ? { id, held: [...held].sort((a, b) => a - b), trigger, action: upgraded, modes } : null
}

function validKeyRule(value: unknown): KeyRule | null {
  if (!value || typeof value !== 'object') return null
  const { index, action, mode } = value as Record<string, unknown>
  if (!isWhole(index, 0, 11) || !canAppPress(index)) return null
  const upgraded = upgradedAction(action)
  if (upgraded?.kind === 'hold_selection' && !canHold(index)) return null
  if (mode != null && !CHORD_MODES.includes(mode as BoardMode)) return null
  return upgraded ? { index, action: upgraded, mode: (mode ?? undefined) as BoardMode | undefined } : null
}

/** Every rule saved on this Mac; empty the first time. */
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
    const chords = (Array.isArray(stored.chords) ? stored.chords : [])
      .map(validChord)
      .filter((rule): rule is ChordRule => rule !== null)
    const savedKeys = (Array.isArray(stored.keys) ? stored.keys : [])
      .map(validKeyRule)
      .filter((rule): rule is KeyRule => rule !== null)
    const keys = savedKeys.flatMap((rule) => {
      if (!canScopeKey(rule.index) || rule.mode !== undefined) return [rule]
      if (stored.version === FORMAT_VERSION) return []
      // An old unscoped rule only applied where that key had no override.
      return CHORD_MODES.filter(mode => !savedKeys.some(other => other.index === rule.index && other.mode === mode))
        .map(mode => ({ ...rule, mode }))
    })
    const pending = (Array.isArray(stored.pending) ? stored.pending : []).filter(
      (index): index is number => isWhole(index, 0, 11),
    )
    return { chords, keys, pending, outdated: stored.version !== FORMAT_VERSION }
  } catch {
    console.error('规则文件不是有效的 JSON，已忽略')
    return EMPTY
  }
}

export async function saveRules(rules: Pick<RuleSet, 'chords' | 'keys' | 'pending'>): Promise<void> {
  const stored: Stored = { version: FORMAT_VERSION, chords: rules.chords, keys: rules.keys }
  // Only once something is owed; an empty list would only be noise in the file.
  if (rules.pending.length > 0) stored.pending = rules.pending
  const text = JSON.stringify(stored, null, 2)
  if (isTauri()) await invoke('save_chords', { contents: text })
  else localStorage.setItem(BROWSER_KEY, text)
}
