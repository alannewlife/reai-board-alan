import { isTauri } from '@tauri-apps/api/core'
import { error as logErrorToApp, info as logInfoToApp } from '@tauri-apps/plugin-log'

/** Anything as one line of text, without throwing on odd values. */
function show(detail: unknown): string {
  if (typeof detail === 'string') return detail
  try {
    return JSON.stringify(detail)
  } catch {
    return String(detail)
  }
}

function line(message: string, details: unknown[]): string {
  return [message, ...details.map(show)].join(' ')
}

/**
 * The app's log file, next to the Rust side; the browser console otherwise.
 * Logging must never be the thing that breaks: a failed write is reported to
 * the console and then dropped.
 */
export function logInfo(message: string, ...details: unknown[]): void {
  if (isTauri()) {
    void logInfoToApp(line(message, details)).catch((error) => console.warn('logging failed', error))
  } else {
    console.info(message, ...details)
  }
}

export function logError(message: string, ...details: unknown[]): void {
  if (isTauri()) {
    void logErrorToApp(line(message, details)).catch((error) => console.warn('logging failed', error))
  } else {
    console.error(message, ...details)
  }
}
