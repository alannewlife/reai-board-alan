// Writes the app icon as a PNG without any dependency: a black rounded square
// with the board's knob in white and a red pointer, as the window is gray with
// red accents. `pnpm tauri icon src-tauri/icons/icon.png` derives every
// platform size from it.
//
//   node scripts/make-icon.mjs

import { deflateSync } from 'node:zlib'
import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const size = 1024

const rgba = new Uint8Array(size * size * 4)
const center = size / 2
const radius = size * 0.22
// The board's black, a little lighter at the top than at the bottom.
const top = [0x33, 0x33, 0x33]
const bottom = [0x13, 0x13, 0x13]
// The keycaps' red (#c9322a), brightened so it still reads at a Dock size.
const red = [0xe2, 0x44, 0x3a]
const clamp01 = (value) => Math.min(1, Math.max(0, value))

function roundedRectCoverage(x, y) {
  const half = size / 2 - size * 0.04
  // Signed distance to a rounded square (negative inside), anti-aliased over 1 px.
  const dx = Math.abs(x - center) - (half - radius)
  const dy = Math.abs(y - center) - (half - radius)
  const distance = Math.min(Math.max(dx, dy), 0) + Math.hypot(Math.max(dx, 0), Math.max(dy, 0)) - radius
  return clamp01(0.5 - distance)
}

function ringCoverage(x, y) {
  const distance = Math.hypot(x - center, y - center)
  const outer = size * 0.3
  const inner = size * 0.21
  return clamp01(outer - distance + 0.5) * clamp01(distance - inner + 0.5)
}

function pointerCoverage(x, y) {
  // A short bar from the ring up to 12 o'clock.
  const halfWidth = size * 0.038
  const y0 = center - size * 0.41
  const y1 = center - size * 0.27
  const cx = Math.min(Math.max(x, center - halfWidth), center + halfWidth)
  const cy = Math.min(Math.max(y, y0), y1)
  return clamp01(halfWidth - Math.hypot(x - cx, y - cy) + 0.5)
}

for (let y = 0; y < size; y++) {
  const t = y / size
  for (let x = 0; x < size; x++) {
    const offset = (y * size + x) * 4
    const background = roundedRectCoverage(x + 0.5, y + 0.5)
    const ring = ringCoverage(x + 0.5, y + 0.5) * background
    const pointer = pointerCoverage(x + 0.5, y + 0.5) * background
    for (let channel = 0; channel < 3; channel++) {
      const black = top[channel] + (bottom[channel] - top[channel]) * t
      const withRing = black + (255 - black) * ring
      rgba[offset + channel] = Math.round(withRing + (red[channel] - withRing) * pointer)
    }
    rgba[offset + 3] = Math.round(255 * background)
  }
}

const crcTable = Array.from({ length: 256 }, (_, n) => {
  let c = n
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
  return c >>> 0
})
const crc32 = (bytes) => {
  let crc = 0xffffffff
  for (const byte of bytes) crc = crcTable[(crc ^ byte) & 0xff] ^ (crc >>> 8)
  return (crc ^ 0xffffffff) >>> 0
}

function chunk(type, data) {
  const length = Buffer.alloc(4)
  length.writeUInt32BE(data.length)
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data])
  const crc = Buffer.alloc(4)
  crc.writeUInt32BE(crc32(body))
  return Buffer.concat([length, body, crc])
}

const header = Buffer.alloc(13)
header.writeUInt32BE(size, 0)
header.writeUInt32BE(size, 4)
header[8] = 8 // bit depth
header[9] = 6 // color type: RGBA
// Rows are prefixed with filter byte 0 (none).
const raw = Buffer.alloc((size * 4 + 1) * size)
for (let y = 0; y < size; y++) {
  raw[y * (size * 4 + 1)] = 0
  Buffer.from(rgba.buffer, y * size * 4, size * 4).copy(raw, y * (size * 4 + 1) + 1)
}

const png = Buffer.concat([
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
  chunk('IHDR', header),
  chunk('IDAT', deflateSync(raw, { level: 9 })),
  chunk('IEND', Buffer.alloc(0)),
])

const out = join(root, 'src-tauri', 'icons', 'icon.png')
mkdirSync(dirname(out), { recursive: true })
writeFileSync(out, png)
console.log(`wrote ${out} (${size}x${size}, ${png.length} bytes)`)
