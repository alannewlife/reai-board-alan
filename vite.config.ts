import { readFileSync } from 'node:fs'
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import tailwindcss from '@tailwindcss/vite'

// Tauri loads the dev server from a fixed port.
const host = process.env.TAURI_DEV_HOST

// For the "?" box of the window: the version, and when this bundle was made.
// The app is asked for its own version; a run in a plain browser shows this one.
const packaged = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf8')) as { version: string }
const now = new Date()
const two = (part: number) => String(part).padStart(2, '0')
const builtAt = `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())} ${two(now.getHours())}:${two(now.getMinutes())}`

export default defineConfig({
  plugins: [vue(), tailwindcss()],
  define: {
    __PACKAGED_VERSION__: JSON.stringify(packaged.version),
    __BUILT_AT__: JSON.stringify(builtAt),
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: 'ws', host, port: 1421 } : undefined,
  },
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  build: {
    target: process.env.TAURI_ENV_PLATFORM === 'windows' ? 'chrome105' : 'safari13',
    minify: !process.env.TAURI_ENV_DEBUG,
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
  },
})
