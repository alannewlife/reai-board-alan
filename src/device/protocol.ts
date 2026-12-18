/**
 * Key binding protocol, shared by the UI and every device bridge.
 *
 * A key's binding is 3 bytes on the keyboard: [class][value low][value high].
 * Values and layouts follow the board's firmware; see the SDK's
 * `kernel/protocol_hid.rs` for the Rust side of the same contract.
 */

import type { BoardMode } from './types'

/** One key's binding as stored on the keyboard. */
export interface KeyBinding {
  keyClass: number
  keyValue: number
}

/** The keyboard stores 20 slots; only the first 12 map to physical inputs. */
export const ACTIVE_KEY_COUNT = 12

/** Key classes the firmware understands. */
export const KEY_CLASS = {
  DEFAULT: 0x00,
  /** Consumer codes: standard media usages or ReAI's private `0x0Fxx` codes. */
  MEDIA: 0x0a,
  /** A real key combination: `(modifier mask << 8) | HID keyboard usage`. */
  KEYBOARD: 0x0b,
  AI_VOICE: 0x0e,
  DISABLE: 0xff,
} as const

export type KeyGroup = 'knob' | 'function' | 'dial'

export interface KeyDef {
  index: number
  group: KeyGroup
  /** Name used in lists and as the drawer title. */
  name: string
}

export const KEY_DEFS: KeyDef[] = [
  { index: 0, group: 'knob', name: '旋钮逆时针' },
  { index: 1, group: 'knob', name: '旋钮顺时针' },
  { index: 2, group: 'knob', name: '旋钮按下' },
  { index: 3, group: 'function', name: 'Tab' },
  { index: 4, group: 'function', name: 'New' },
  { index: 5, group: 'function', name: 'Esc' },
  { index: 6, group: 'function', name: '语音' },
  { index: 7, group: 'function', name: 'Action' },
  { index: 8, group: 'function', name: 'Enter' },
  { index: 9, group: 'dial', name: 'YOLO' },
  { index: 10, group: 'dial', name: 'PLAN' },
  { index: 11, group: 'dial', name: 'CHAT' },
]

export const GROUP_NAMES: Record<KeyGroup, string> = {
  knob: '旋钮',
  function: '功能键',
  dial: '拨杆',
}

/** Physical order on the board, top to bottom / left to right. */
const DISPLAY_ORDER: Record<KeyGroup, number[]> = {
  knob: [0, 2, 1],
  function: [3, 4, 5, 6, 7, 8],
  dial: [9, 11, 10],
}

export function keysInGroup(group: KeyGroup): KeyDef[] {
  return DISPLAY_ORDER[group].map((index) => KEY_DEFS[index])
}

export const UNBOUND: KeyBinding = { keyClass: KEY_CLASS.DEFAULT, keyValue: 0x0000 }
export const DISABLED: KeyBinding = { keyClass: KEY_CLASS.DISABLE, keyValue: 0x0000 }

/** Factory default value per physical key (the SDK's `get_default_key_value`). */
const FACTORY_VALUES = [0x0f07, 0x0f08, 0x0f09, 0x0f01, 0x0f02, 0x0f03, 0x0f04, 0x0f05, 0x0f06, 0x0f0a, 0x0f0b, 0x0f0c]

export function factoryDefaults(): KeyBinding[] {
  return FACTORY_VALUES.map((keyValue) => ({ keyClass: KEY_CLASS.MEDIA, keyValue }))
}

export function cloneBindings(bindings: KeyBinding[]): KeyBinding[] {
  return bindings.map((binding) => ({ ...binding }))
}

export function sameBinding(a: KeyBinding, b: KeyBinding): boolean {
  return a.keyClass === b.keyClass && a.keyValue === b.keyValue
}

// ---------------------------------------------------------------------------
// Media / app actions
// ---------------------------------------------------------------------------

/**
 * Standard HID consumer usages: the media keys an ordinary computer keyboard
 * has. The keyboard sends these by itself, so they work with no app running.
 * (Needs confirmation on real hardware: the firmware is expected to forward
 * whatever usage it is given.)
 */
export interface MediaOption {
  label: string
  /** HID consumer usage (page 0x0C). */
  usage: number
}

export interface MediaGroup {
  name: string
  options: MediaOption[]
}

export const MEDIA_GROUPS: MediaGroup[] = [
  {
    name: '播放',
    options: [
      { label: '上一曲', usage: 0x00b6 },
      { label: '播放 / 暂停', usage: 0x00cd },
      { label: '下一曲', usage: 0x00b5 },
      { label: '停止', usage: 0x00b7 },
    ],
  },
  {
    name: '音量',
    options: [
      { label: '音量−', usage: 0x00ea },
      { label: '音量+', usage: 0x00e9 },
      { label: '静音', usage: 0x00e2 },
    ],
  },
  {
    name: '亮度',
    options: [
      { label: '亮度−', usage: 0x0070 },
      { label: '亮度+', usage: 0x006f },
    ],
  },
]

/** All of the above, flat, for looking a stored value up. */
export const MEDIA_OPTIONS: MediaOption[] = MEDIA_GROUPS.flatMap((group) => group.options)

/**
 * ReAI's private `0x0F0x` codes: what the keys hold from the factory. The
 * keyboard sends them, but only the ReAI desktop app knows what to do with
 * them, so Alan doesn't offer them as choices; it keeps whatever is stored
 * and names it here.
 */
export interface ReaiAction {
  label: string
  value: number
}

export const REAI_ACTIONS: ReaiAction[] = [
  { label: 'Tab（应用）', value: 0x0f01 },
  { label: 'New', value: 0x0f02 },
  { label: 'Esc（应用）', value: 0x0f03 },
  { label: 'AI 语音', value: 0x0f04 },
  { label: 'Action', value: 0x0f05 },
  { label: 'Enter（应用）', value: 0x0f06 },
  { label: '音量−', value: 0x0f07 },
  { label: '音量+', value: 0x0f08 },
  { label: '静音', value: 0x0f09 },
  { label: 'YOLO 模式', value: 0x0f0a },
  { label: 'PLAN 模式', value: 0x0f0b },
  { label: 'CHAT 模式', value: 0x0f0c },
]

/** The system media key that means the same as a private ReAI code. */
export const REAI_STANDARD_EQUIVALENT: Record<number, number> = {
  0x0f07: 0x00ea, // 音量−
  0x0f08: 0x00e9, // 音量+
  0x0f09: 0x00e2, // 静音
}

/** `0x0F10..=0x0FFF` are script triggers, executed by the ReAI desktop app. */
const REAI_SCRIPT_MIN = 0x0f10
const REAI_SCRIPT_MAX = 0x0fff

function isReaiScript(value: number): boolean {
  return value >= REAI_SCRIPT_MIN && value <= REAI_SCRIPT_MAX
}

// ---------------------------------------------------------------------------
// Keyboard shortcuts
// ---------------------------------------------------------------------------

/**
 * The `fn` bit of an action the app presses. It is no HID modifier — the
 * keyboard has no code for it — so it only exists in [`AppAction`], never in
 * what is written to the board.
 */
export const MOD_FN = 0x100

/** The standard HID modifier byte. Left and right are distinct bits. */
export interface Modifier {
  bit: number
  /** Mac symbol shown in the preview. */
  symbol: string
  /** Name shown on the on-screen keyboard. */
  label: string
}

export const MODIFIERS: Modifier[] = [
  { bit: 0x01, symbol: '⌃', label: 'Ctrl' },
  { bit: 0x02, symbol: '⇧', label: 'Shift' },
  { bit: 0x04, symbol: '⌥', label: 'Opt' },
  { bit: 0x08, symbol: '⌘', label: 'Cmd' },
  { bit: 0x10, symbol: '⌃', label: 'Ctrl' },
  { bit: 0x20, symbol: '⇧', label: 'Shift' },
  { bit: 0x40, symbol: '⌥', label: 'Opt' },
  { bit: 0x80, symbol: '⌘', label: 'Cmd' },
]

export function splitShortcut(keyValue: number): { mods: number; usage: number } {
  return { mods: (keyValue >> 8) & 0xff, usage: keyValue & 0xff }
}

export function makeShortcut(mods: number, usage: number): KeyBinding {
  return { keyClass: KEY_CLASS.KEYBOARD, keyValue: ((mods & 0xff) << 8) | (usage & 0xff) }
}

/** Browser `KeyboardEvent.code` of a modifier → its bit; `Fn` is [`MOD_FN`]. */
export const EVENT_CODE_TO_MOD: Record<string, number> = {
  Fn: MOD_FN,
  ControlLeft: 0x01,
  ShiftLeft: 0x02,
  AltLeft: 0x04,
  MetaLeft: 0x08,
  OSLeft: 0x08,
  ControlRight: 0x10,
  ShiftRight: 0x20,
  AltRight: 0x40,
  MetaRight: 0x80,
  OSRight: 0x80,
}

// ---------------------------------------------------------------------------
// On-screen keyboard
// ---------------------------------------------------------------------------

export interface VkItem {
  type: 'key' | 'gap'
  label?: string
  /** HID keyboard usage of a main key. */
  usage?: number
  /** HID modifier bit of a modifier key. */
  mod?: number
  /** Relative width in key units. */
  w: number
  /** Explains a symbol-only key on hover. */
  title?: string
  /**
   * Only an app-pressed action can use this key (`fn`): the keyboard cannot
   * send it. Drawn as unusable unless the picker allows it.
   */
  appOnly?: boolean
}

const key = (label: string, usage: number, w = 1): VkItem => ({ type: 'key', label, usage, w })
const mod = (label: string, bit: number, w = 1, title?: string): VkItem => ({ type: 'key', label, mod: bit, w, title })
const gap = (w = 0.5): VkItem => ({ type: 'gap', w })

/**
 * The MacBook keyboard, without its nav cluster. Every row is 15 key units
 * wide; the keys a MacBook lacks are in VK_EXTRA_KEYS.
 */
export const VK_ROWS: VkItem[][] = [
  [
    key('Esc', 0x29, 1.5),
    gap(),
    key('F1', 0x3a),
    key('F2', 0x3b),
    key('F3', 0x3c),
    key('F4', 0x3d),
    gap(),
    key('F5', 0x3e),
    key('F6', 0x3f),
    key('F7', 0x40),
    key('F8', 0x41),
    gap(),
    key('F9', 0x42),
    key('F10', 0x43),
    key('F11', 0x44),
    key('F12', 0x45),
  ],
  [
    key('`', 0x35),
    key('1', 0x1e),
    key('2', 0x1f),
    key('3', 0x20),
    key('4', 0x21),
    key('5', 0x22),
    key('6', 0x23),
    key('7', 0x24),
    key('8', 0x25),
    key('9', 0x26),
    key('0', 0x27),
    key('-', 0x2d),
    key('=', 0x2e),
    key('⌫\u00A0退格', 0x2a, 2),
  ],
  [
    key('Tab', 0x2b, 1.5),
    key('Q', 0x14),
    key('W', 0x1a),
    key('E', 0x08),
    key('R', 0x15),
    key('T', 0x17),
    key('Y', 0x1c),
    key('U', 0x18),
    key('I', 0x0c),
    key('O', 0x12),
    key('P', 0x13),
    key('[', 0x2f),
    key(']', 0x30),
    key('\\', 0x31, 1.5),
  ],
  [
    key('Caps\nLock', 0x39, 1.75),
    key('A', 0x04),
    key('S', 0x16),
    key('D', 0x07),
    key('F', 0x09),
    key('G', 0x0a),
    key('H', 0x0b),
    key('J', 0x0d),
    key('K', 0x0e),
    key('L', 0x0f),
    key(';', 0x33),
    key("'", 0x34),
    key('Enter', 0x28, 2.25),
  ],
  [
    mod('Shift', 0x02, 2.25),
    key('Z', 0x1d),
    key('X', 0x1b),
    key('C', 0x06),
    key('V', 0x19),
    key('B', 0x05),
    key('N', 0x11),
    key('M', 0x10),
    key(',', 0x36),
    key('.', 0x37),
    key('/', 0x38),
    mod('Shift', 0x20, 2.75),
  ],
  [
    // HID has no code for `fn`, so the firmware can never send it; the app can.
    { type: 'key', label: 'fn', mod: MOD_FN, w: 1, appOnly: true },
    mod('⌃', 0x01, 1, 'Control'),
    mod('⌥', 0x04, 1, 'Option'),
    mod('⌘', 0x08, 1.25, 'Command'),
    key('Space', 0x2c, 3.25),
    mod('⌘', 0x80, 1.25, 'Command'),
    mod('⌥', 0x40, 1, 'Option'),
    mod('⌃', 0x10, 1, 'Control'),
    gap(0.25),
    key('←', 0x50),
    key('↑', 0x52),
    key('↓', 0x51),
    key('→', 0x4f),
  ],
]

/** Keys a MacBook does not have: navigation, forward delete, and F13–F20. */
export const VK_EXTRA_KEYS: VkItem[][] = [
  [key('Home', 0x4a), key('End', 0x4d), key('Page Up', 0x4b), key('Page Down', 0x4e), key('⌦\u00A0删除', 0x4c)],
  [
    key('F13', 0x68),
    key('F14', 0x69),
    key('F15', 0x6a),
    key('F16', 0x6b),
    key('F17', 0x6c),
    key('F18', 0x6d),
    key('F19', 0x6e),
    key('F20', 0x6f),
  ],
]

/** HID usage → label on the on-screen keyboard (main keys only). */
const USAGE_LABELS: Record<number, string> = {}
for (const row of [VK_ROWS, VK_EXTRA_KEYS].flat()) {
  for (const item of row) {
    if (item.type === 'key' && item.usage !== undefined) USAGE_LABELS[item.usage] = (item.label ?? '').replace(/[\n\u00A0]/g, ' ')
  }
}

/** Browser `KeyboardEvent.code` → HID keyboard usage, for the recorder. */
export const EVENT_CODE_TO_USAGE: Record<string, number> = {
  Escape: 0x29,
  Backquote: 0x35,
  Digit1: 0x1e,
  Digit2: 0x1f,
  Digit3: 0x20,
  Digit4: 0x21,
  Digit5: 0x22,
  Digit6: 0x23,
  Digit7: 0x24,
  Digit8: 0x25,
  Digit9: 0x26,
  Digit0: 0x27,
  Minus: 0x2d,
  Equal: 0x2e,
  Backspace: 0x2a,
  Tab: 0x2b,
  KeyQ: 0x14,
  KeyW: 0x1a,
  KeyE: 0x08,
  KeyR: 0x15,
  KeyT: 0x17,
  KeyY: 0x1c,
  KeyU: 0x18,
  KeyI: 0x0c,
  KeyO: 0x12,
  KeyP: 0x13,
  BracketLeft: 0x2f,
  BracketRight: 0x30,
  Backslash: 0x31,
  CapsLock: 0x39,
  KeyA: 0x04,
  KeyS: 0x16,
  KeyD: 0x07,
  KeyF: 0x09,
  KeyG: 0x0a,
  KeyH: 0x0b,
  KeyJ: 0x0d,
  KeyK: 0x0e,
  KeyL: 0x0f,
  Semicolon: 0x33,
  Quote: 0x34,
  Enter: 0x28,
  KeyZ: 0x1d,
  KeyX: 0x1b,
  KeyC: 0x06,
  KeyV: 0x19,
  KeyB: 0x05,
  KeyN: 0x11,
  KeyM: 0x10,
  Comma: 0x36,
  Period: 0x37,
  Slash: 0x38,
  Space: 0x2c,
  F1: 0x3a,
  F2: 0x3b,
  F3: 0x3c,
  F4: 0x3d,
  F5: 0x3e,
  F6: 0x3f,
  F7: 0x40,
  F8: 0x41,
  F9: 0x42,
  F10: 0x43,
  F11: 0x44,
  F12: 0x45,
  F13: 0x68,
  F14: 0x69,
  F15: 0x6a,
  F16: 0x6b,
  F17: 0x6c,
  F18: 0x6d,
  F19: 0x6e,
  F20: 0x6f,
  Home: 0x4a,
  PageUp: 0x4b,
  Delete: 0x4c,
  End: 0x4d,
  PageDown: 0x4e,
  ArrowRight: 0x4f,
  ArrowLeft: 0x50,
  ArrowDown: 0x51,
  ArrowUp: 0x52,
}

// ---------------------------------------------------------------------------
// Human-readable descriptions
// ---------------------------------------------------------------------------

const hex2 = (value: number) => value.toString(16).toUpperCase().padStart(2, '0')
const hex4 = (value: number) => value.toString(16).toUpperCase().padStart(4, '0')

/** The modifier symbols of `mods`, `fn` first, e.g. `['fn', '⌘']` or `['⌃', '⇧']`. */
function modifierList(mods: number): string[] {
  const hid = MODIFIERS.filter((item) => (mods & item.bit) !== 0).map((item) => item.symbol)
  return (mods & MOD_FN) !== 0 ? ['fn', ...hid] : hid
}

export function modifierSymbols(mods: number): string {
  return modifierList(mods).join('')
}

/** `⌘ + Tab`, `⌃⌥⌘ + T`, or just `Tab`. */
export function shortcutText(mods: number, usage: number | null): string {
  const symbols = modifierSymbols(mods)
  const name = usage ? (USAGE_LABELS[usage] ?? `0x${hex2(usage)}`) : ''
  if (symbols && name) return `${symbols} + ${name}`
  return symbols || name
}

/** The pieces of a shortcut, e.g. `['⌘', 'Tab']`, for drawing it as keycaps. */
export function shortcutParts(mods: number, usage: number | null): string[] {
  const name = usage ? [USAGE_LABELS[usage] ?? `0x${hex2(usage)}`] : []
  return [...modifierList(mods), ...name]
}

/** Whether a shortcut is whole enough to save: a main key, or `fn` on its own. */
export function shortcutIsComplete(mods: number, usage: number | null): boolean {
  return usage !== null || mods === MOD_FN
}

// ---------------------------------------------------------------------------
// What the app presses: chords and single keys
// ---------------------------------------------------------------------------

/**
 * An action that Alan presses on this Mac. Unlike a
 * `KeyBinding` it may include `fn` (the [`MOD_FN`] bit of `mods`), because
 * the app types it like a hand would, where the keyboard has no code for it.
 * `nothing` is a key mapped to nothing: the app sees it go down, and does
 * nothing — so it can still be held for a chord.
 */
export type AppAction = { kind: 'hold_selection' } | { kind: 'toggle_selection' } | { kind: 'shortcut'; mods: number; usage: number } | { kind: 'media'; usage: number } | { kind: 'nothing' }

/** A key that does nothing at all. */
export const NOTHING: AppAction = { kind: 'nothing' }

/**
 * `fn` and nothing else: the board key it is bound to is the Mac's `fn` key.
 * A tap of it moves on to the next input source (Alan does that itself, since
 * macOS answers only the real key); held, it holds `fn` down, which is what
 * an input method can listen for — speech while it is held.
 */
export function isFnAlone(action: AppAction): boolean {
  return action.kind === 'shortcut' && action.mods === MOD_FN && action.usage === 0
}

export function shortcutAction(mods: number, usage: number): AppAction {
  return { kind: 'shortcut', mods, usage }
}

export function mediaAction(usage: number): AppAction {
  return { kind: 'media', usage }
}

/** `fn ⌘ + [`, `静音`, or `不映射`. */
export function describeAction(action: AppAction): string {
  if (action.kind === 'shortcut') return shortcutText(action.mods, action.usage)
  if (action.kind === 'hold_selection') return '按住选择'
  if (action.kind === 'toggle_selection') return '选择开关'
  if (action.kind === 'nothing') return '不映射'
  return MEDIA_OPTIONS.find((option) => option.usage === action.usage)?.label ?? `0x${hex4(action.usage)}`
}

/** The caps an action is drawn as. */
export function actionParts(action: AppAction): string[] {
  if (action.kind === 'shortcut') return shortcutParts(action.mods, action.usage)
  return [describeAction(action)]
}

/**
 * Hold one or two keys, then press another: the app answers with `action`.
 * The keyboard knows nothing about chords — it only reports which keys are
 * down — so nothing here is written to it.
 */
export interface ChordRule {
  id: string
  /** Keys held first, sorted; at most `CHORD_MAX_HELD`. */
  held: number[]
  /** The key pressed while those are down. */
  trigger: number
  action: AppAction
  /** Dial positions it applies to; `null` for every position. */
  modes: BoardMode[] | null
}

/**
 * A key whose action the app presses itself. The keyboard keeps that key on
 * its factory code — the system ignores it, the app sees the key — so the
 * action can be anything a Mac can type, `fn` included, and a key that takes
 * part in a chord can wait before acting on its own.
 */
export interface KeyRule {
  mode?: BoardMode
  index: number
  action: AppAction
}

/** The keys and the knob can have separate settings for each dial position. */
export function canScopeKey(index: number): boolean {
  return index >= 0 && index <= 8
}

/** Keys that are ever pressed as far as the app can see: 0–10. */
export function canAppPress(index: number): boolean {
  return index >= 0 && index <= 10
}

/** How many keys a chord may ask to be held at once. */
export const CHORD_MAX_HELD = 2

/** Knob rotation (0, 1) is a pulse with no "held" state, so it cannot be held. */
export function canHold(index: number): boolean {
  return index >= 2 && index <= 8
}

/** Anything that can be held can also be the key pressed last; so can turning the knob. */
export function canTrigger(index: number): boolean {
  return index >= 0 && index <= 8
}

/** The keys offered as "先按住", in board order. */
export const HOLDABLE_KEYS: KeyDef[] = KEY_DEFS.filter((key) => canHold(key.index))

/** The keys offered as "再按一下", in board order. */
export const TRIGGER_KEYS: KeyDef[] = KEY_DEFS.filter((key) => canTrigger(key.index))

const KNOB_NAMES: Record<number, string> = { 0: '旋钮左转', 1: '旋钮右转' }

/** `旋钮左转` reads better here than the SDK's `旋钮逆时针`; other keys keep their name. */
export function keyName(index: number): string {
  return KNOB_NAMES[index] ?? KEY_DEFS[index].name
}

export const CHORD_MODES: BoardMode[] = ['YOLO', 'CHAT', 'PLAN']

/** The CSS class that lights a dial position in its color on the board: YOLO red, CHAT blue, PLAN green. */
export function modeClass(mode: BoardMode): string {
  return `mode-${mode.toLowerCase()}`
}

/** `旋钮按下 + Enter`. */
export function describeHeld(keys: number[]): string {
  return [...keys].sort((a, b) => a - b).map(keyName).join(' + ')
}

/** `所有档位`, or `仅 PLAN`. */
export function describeModes(modes: BoardMode[] | null): string {
  return modes === null ? '所有档位' : `仅 ${modes.join(' / ')}`
}

/** `按住 旋钮按下 再 旋钮左转`. */
export function describeTrigger(held: number[], trigger: number | null): string {
  return `按住 ${describeHeld(held)}${trigger === null ? '' : ` 再 ${keyName(trigger)}`}`
}

/** Whether two chords answer to the same keys in at least one shared dial position. */
export function sameTrigger(
  a: Pick<ChordRule, 'held' | 'trigger' | 'modes'>,
  b: Pick<ChordRule, 'held' | 'trigger' | 'modes'>,
): boolean {
  if (a.trigger !== b.trigger || describeHeld(a.held) !== describeHeld(b.held)) return false
  const theirs = b.modes
  return a.modes === null || theirs === null || a.modes.some((mode) => theirs.includes(mode))
}

/**
 * Whether the app can see this key being pressed while it is bound like this.
 * Over USB the board reports the knob, the voice key, Action and Enter by
 * position, whatever they are bound to; Tab, New, Esc and the dial positions
 * are only reported while they carry their factory codes. (Seen on the board
 * over USB: a New key rebound to a plain shortcut no longer lights up.
 * Over Bluetooth every key needs its factory code.)
 */
export function visibleToApp(index: number, binding: KeyBinding | undefined): boolean {
  if (index <= 2 || (index >= 6 && index <= 8)) return true
  const factory = factoryDefaults()[index]
  return binding?.keyClass === factory.keyClass && binding.keyValue === factory.keyValue
}

/**
 * Whether the app sees this key right now. A key it presses itself sits on its
 * factory code on the keyboard (or will, once the keyboard is back), so that
 * one is seen whatever is stored there at the moment.
 */
export function appSeesKey(index: number, binding: KeyBinding | undefined, keys: KeyRule[]): boolean {
  return keys.some((rule) => rule.index === index) || visibleToApp(index, binding)
}

/**
 * Whether a key is exactly as it left the factory: no rule of the app's, and
 * its factory code still on the keyboard. Its light on the board stays white
 * then; a key that was changed gets the other colour.
 */
export function isFactoryKey(index: number, binding: KeyBinding | undefined, keys: KeyRule[]): boolean {
  if (keys.some((rule) => rule.index === index)) return false
  const factory = factoryDefaults()[index]
  return binding?.keyClass === factory.keyClass && binding.keyValue === factory.keyValue
}

/**
 * Who carries a key out is not asked of anyone: the app presses every key it
 * can, `fn` or not, and the keyboard keeps that key on its factory code. A
 * changed key is no use on the keyboard: over Bluetooth it has no way to send
 * a key to the Mac at all (the app's link to it is not the system's keyboard
 * link), and off its factory code the app does not see the key pressed — over
 * Bluetooth every key, over USB Tab, New, Esc and the dial. `fn`, which the
 * keyboard has no code for, and a key held in a chord, whose own action has to
 * wait for its release, are covered the same way. The one key left to the
 * keyboard is the CHAT position, which is never pressed.
 */
export function appMustPress(index: number): boolean {
  return canAppPress(index)
}

export interface ChordDraft {
  held: number[]
  trigger: number | null
  modes: BoardMode[] | null
}

export interface ChordProblem {
  /** Errors block saving; warnings only tell the person. */
  kind: 'error' | 'warning'
  message: string
}

/** What is wrong with a chord about to be saved. `keys` are the app-pressed single keys. */
export function checkChord(draft: ChordDraft, others: ChordRule[], bindings: KeyBinding[], keys: KeyRule[] = []): ChordProblem[] {
  const problems: ChordProblem[] = []
  if (draft.held.length === 0) {
    problems.push({ kind: 'error', message: '先选至少一个按住的键' })
  }
  if (draft.trigger === null) {
    problems.push({ kind: 'error', message: '再选一个触发的键' })
  } else if (draft.held.includes(draft.trigger)) {
    problems.push({ kind: 'error', message: `“${keyName(draft.trigger)}”不能既按住又触发` })
  } else if (draft.held.length > 0) {
    const trigger = draft.trigger
    const clash = others.find((other) => sameTrigger(other, { held: draft.held, trigger, modes: draft.modes }))
    if (clash) {
      problems.push({ kind: 'error', message: `已有一个相同的组合（${describeModes(clash.modes)}），改一下按键或档位` })
    }
  }

  // A key the app presses itself sits on its factory code (now, or as soon as
  // the keyboard is back), so the app does see it.
  const pressedByApp = (index: number) => keys.some((rule) => rule.index === index)
  const inChord = [...draft.held, ...(draft.trigger === null ? [] : [draft.trigger])]
  const unseen = inChord.filter((index, i) => inChord.indexOf(index) === i && !pressedByApp(index) && !visibleToApp(index, bindings[index]))
  if (unseen.length > 0) {
    const names = unseen.map(keyName).join('、')
    problems.push({
      kind: 'warning',
      message: `${names} 现在不是出厂设置，应用看不到它被按下，这个组合不会生效。打开它的设置页重新保存一次，或点“恢复出厂”。`,
    })
  }
  // A key that is the Mac's `fn` key is held down as `fn`: no chord can be made with it.
  const fnKeys = inChord.filter(
    (index, i) => inChord.indexOf(index) === i && keys.some((rule) => rule.index === index && isFnAlone(rule.action)),
  )
  if (fnKeys.length > 0) {
    problems.push({
      kind: 'error',
      message: `${fnKeys.map(keyName).join('、')} 现在是 fn 键：按住它就是按住 fn，不能再参与组合。换一个键。`,
    })
  }
  return problems
}

/** Who answers when a key is pressed by itself. */
export type SoloBehavior = 'app' | 'board' | 'none'

/**
 * What a key does on its own right now: the app presses it (when it is let
 * go, so that holding it for a chord sets nothing off), the keyboard sends it
 * at once (nothing can hold that back), or nothing happens.
 */
export function soloBehavior(index: number, binding: KeyBinding | undefined, keys: KeyRule[]): SoloBehavior {
  if (keys.some((rule) => rule.index === index)) return 'app'
  const kind = describeBinding(binding).kind
  return kind === 'shortcut' || kind === 'media' ? 'board' : 'none'
}

export type BindingKind = 'hold_selection' | 'toggle_selection' | 'unbound' | 'disabled' | 'shortcut' | 'media' | 'reai' | 'script' | 'ai-voice' | 'unknown'

export interface BindingInfo {
  kind: BindingKind
  /** What the key does. */
  title: string
  /** Why it may not act on its own, when it depends on the ReAI desktop app. */
  note: string | null
  /** Whether the key counts as 已绑定 (green dot). */
  bound: boolean
}

const NEEDS_REAI = '需要 ReAI 桌面端执行'

export function describeBinding(binding: KeyBinding | undefined): BindingInfo {
  if (!binding) return { kind: 'unknown', title: '—', note: null, bound: false }
  const { keyClass, keyValue } = binding

  if (keyClass === KEY_CLASS.DISABLE) {
    return { kind: 'disabled', title: '不映射', note: null, bound: false }
  }
  if (keyClass === KEY_CLASS.DEFAULT && keyValue === 0) {
    return { kind: 'unbound', title: '未绑定', note: null, bound: false }
  }
  if (keyClass === KEY_CLASS.KEYBOARD) {
    const { mods, usage } = splitShortcut(keyValue)
    return {
      kind: 'shortcut',
      title: shortcutText(mods, usage || null),
      note: usage === 0 ? '没有主键' : null,
      bound: usage !== 0,
    }
  }
  if (keyClass === KEY_CLASS.AI_VOICE) {
    return { kind: 'ai-voice', title: 'AI 语音', note: NEEDS_REAI, bound: true }
  }
  if (keyClass === KEY_CLASS.MEDIA) {
    const media = MEDIA_OPTIONS.find((option) => option.usage === keyValue)
    if (media) return { kind: 'media', title: media.label, note: null, bound: true }
    const reai = REAI_ACTIONS.find((option) => option.value === keyValue)
    if (reai) return { kind: 'reai', title: reai.label, note: NEEDS_REAI, bound: true }
    if (isReaiScript(keyValue)) {
      return { kind: 'script', title: `脚本 0x${hex4(keyValue)}`, note: NEEDS_REAI, bound: true }
    }
  }
  return {
    kind: 'unknown',
    title: `未知 0x${hex2(keyClass)} / 0x${hex4(keyValue)}`,
    note: null,
    bound: true,
  }
}

/**
 * The action the app presses that means the same as what is stored on the
 * keyboard, if it is one the app can make. A plain shortcut, a standard media
 * key or "mapped to nothing" can; a factory code (for the ReAI desktop app) is
 * left alone.
 */
export function appActionFor(binding: KeyBinding | undefined): AppAction | null {
  if (!binding) return null
  const info = describeBinding(binding)
  if (info.kind === 'disabled') return NOTHING
  if (info.kind === 'shortcut') {
    const { mods, usage } = splitShortcut(binding.keyValue)
    return shortcutIsComplete(mods, usage) ? shortcutAction(mods, usage) : null
  }
  if (info.kind === 'media') return mediaAction(binding.keyValue)
  return null
}

/**
 * What a key does, counting the rule the app presses it by: that wins over
 * whatever is stored on the keyboard (which is only the factory code anyway).
 */
export function describeKey(index: number, binding: KeyBinding | undefined, keys: KeyRule[]): BindingInfo {
  const rule = keys.find((rule) => rule.index === index)
  if (rule) {
    // Mapped to nothing, by the app: the same thing as when the keyboard does it, down to the light being off.
    if (rule.action.kind === 'nothing') return { kind: 'disabled', title: '不映射', note: null, bound: false }
    return { kind: rule.action.kind, title: describeAction(rule.action), note: null, bound: true }
  }
  return describeBinding(binding)
}

/** Label for the binding a drawer is about to save. */
export function describeDraft(tab: 'shortcut' | 'media', mods: number, usage: number | null, mediaValue: number | null): string {
  if (tab === 'shortcut') return shortcutText(mods, usage)
  return MEDIA_OPTIONS.find((option) => option.usage === mediaValue)?.label ?? ''
}
