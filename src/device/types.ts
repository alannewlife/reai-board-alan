/**
 * The contract between the UI and whatever talks to the keyboard. The mock
 * bridge (browser) and the Tauri bridge (real device) implement the same shape,
 * so the UI never knows which one it is talking to.
 */

import type { AppAction, KeyBinding } from './protocol'

export type ConnectionKind = 'usb' | 'ble'

/** `busy` = another app holds the board's microphone lease. */
export type MicStatus = 'idle' | 'streaming' | 'busy' | 'unsupported'

export interface DeviceInfo {
  connection: ConnectionKind
  firmwareVersion: string
  /** 0–100; 0 when the board does not report one. */
  battery: number
  charging: boolean
  chipId: string
}

export interface MicState {
  /** Whether the virtual microphone driver is installed. */
  installed: boolean
  status: MicStatus
}

export type BoardMode = 'CHAT' | 'YOLO' | 'PLAN'

/**
 * What Alan does about a keyboard that is not connected. After a minute
 * without a connection the keyboard goes to sleep and stops advertising;
 * pressing any of its keys wakes it.
 */
export type SearchState = 'usb_only' | 'bluetooth' | 'bound_elsewhere'

/** An app a profile can be for, named the way macOS tells apps apart. */
export interface AppInfo {
  bundleId: string
  /** The name a person recognizes. */
  name: string
  /** Where the app is on disk. */
  path: string
}

/** What there is to choose from when an app is added to a profile. */
export interface AppList {
  /** The app that was in front before this one, if it is open now and one is known. */
  recent: AppInfo | null
  /** The apps open now, by name; this app is not among them. */
  running: AppInfo[]
}

export type BridgeEvent =
  | { type: 'connection'; connection: ConnectionKind | null; deviceInfo: DeviceInfo | null }
  /** Told whenever what Alan does about a keyboard that is not connected changes. */
  | { type: 'search'; search: SearchState }
  | { type: 'bindings'; bindings: KeyBinding[] }
  | { type: 'key'; index: number; pressed: boolean }
  /**
   * Where the dial is, as the keyboard itself said (`src-tauri/src/dial.rs`);
   * `null` until it has — after connecting, and after the SDK guessed at CHAT,
   * which is not believed.
   */
  | { type: 'mode'; mode: BoardMode | null }
  | { type: 'mic'; mic: MicState }
  /** Keyboard apps that were already open before Alan; the board is not used until they are gone. */
  | { type: 'conflict'; holders: string[] }
  /** Worth knowing, but not a problem — e.g. another keyboard app opened after Alan. */
  | { type: 'selection'; active: boolean }
  | { type: 'notice'; message: string }
  | { type: 'error'; message: string }
  /** The app pressed keys on the Mac for a rule; `error` says why it could not. */
  | { type: 'executed'; action: AppAction; error: string | null }
  | { type: 'error'; message: string }

export interface DeviceBridge {
  /** Starts talking to the keyboard and reports everything through `onEvent`. */
  start(onEvent: (event: BridgeEvent) => void): Promise<void>
  stop(): Promise<void>
  readKeyConfig(): Promise<KeyBinding[]>
  /** Writes one key and returns the keyboard's full configuration afterwards. */
  writeKeyBinding(index: number, binding: KeyBinding): Promise<KeyBinding[]>
  resetKeyConfig(): Promise<KeyBinding[]>
  installMic(): Promise<void>
  uninstallMic(): Promise<void>
  /** Re-checks for conflicting apps and connects if the keyboard is free. */
  retryAfterConflict(): Promise<void>
  /** Whether macOS lets the app press keys; `null` where nothing does (the mock). */
  accessStatus(): Promise<boolean | null>
  /** Shows macOS's Accessibility prompt, with the app put on its list. */
  requestAccess(): Promise<void>
  /** Opens System Settings on the Accessibility list. */
  openAccessSettings(): Promise<void>
  /** Opens System Settings on the Input Monitoring list, which the keyboard's USB interface needs. */
  openInputMonitoringSettings(): Promise<void>
  /** Where the app is on disk, for adding a development build to that list by hand. */
  appPath(): Promise<string | null>
  /** Presses an action right now. */
  pressAction(action: AppAction): Promise<void>
  /** Plays a chord through the rules of the profile being edited, as if the keyboard had sent it. */
  simulateChord(held: number[], trigger: number, profile: string | null): Promise<void>
  /** The apps open now, and the one that was in front before this one. */
  listApps(): Promise<AppList>
  /** Asks for an app that is not open; `null` when nothing was chosen. */
  pickApp(): Promise<AppInfo | null>
  /** An app by its bundle identifier, open or not; `null` when the system knows none. */
  appNamed(bundleId: string): Promise<AppInfo | null>
  /** An app's icon as a data URL; `null` where none can be drawn. */
  appIcon(path: string): Promise<string | null>
}
