/**
 * The apps on this Mac, as the application profiles name them: which are open,
 * one picked in a panel, an app by its bundle identifier, and an icon to show.
 *
 * A bridge of its own: the configuration window asks the system for these
 * itself, where it has no keyboard to start.
 */

import { reactive } from 'vue'
import { createBridge } from '../device'
import type { AppInfo, AppList } from '../device/types'

const system = createBridge()

/** The apps open now, and the one that was in front before this one. */
export async function listApps(): Promise<AppList> {
  return system.listApps()
}

/** Asks for an app that is not open; `null` when nothing was chosen. */
export function pickApp(): Promise<AppInfo | null> {
  return system.pickApp()
}

/** An app by its bundle identifier, open or not; `null` when the system knows none. */
export async function appNamed(bundleId: string): Promise<AppInfo | null> {
  try {
    return await system.appNamed(bundleId)
  } catch {
    return null
  }
}

/** Each icon is asked for once, however many places show it. */
const icons = reactive(new Map<string, Promise<string | null>>())

/** The icon of whatever is at `path`, as the window can show it; `null` where none can be drawn. */
export function appIcon(path: string): Promise<string | null> {
  let asked = icons.get(path)
  if (!asked) {
    asked = system.appIcon(path).catch(() => null)
    icons.set(path, asked)
  }
  return asked
}
