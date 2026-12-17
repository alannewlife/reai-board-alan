// Checks every package in src-tauri/Cargo.lock against the official crates.io
// index, so a mirror cannot quietly hand us a different crate than the one
// crates.io publishes. Exits non-zero on any mismatch.
//
//   node scripts/verify-lock.mjs

import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const lockText = readFileSync(join(root, 'src-tauri', 'Cargo.lock'), 'utf8')

// Cargo.lock is TOML, but a regular one: a flat list of `[[package]]` tables.
// Read the four fields we need instead of pulling in a TOML parser.
function readPackages(text) {
  return text
    .split('[[package]]')
    .slice(1)
    .map((block) => Object.fromEntries(
      ['name', 'version', 'source', 'checksum'].map((field) => {
        const match = block.match(new RegExp(`^${field} = "([^"]*)"`, 'm'))
        return [field, match?.[1]]
      }),
    ))
}

const packages = readPackages(lockText).filter((pkg) => pkg.checksum && !pkg.source?.startsWith('git'))

// Group by crate so each index file is fetched once.
// A crate's index file lives at index.crates.io/{a}/{b}/{name} (1-4 letter
// names have special paths, which crates.io documents).
function indexPath(name) {
  const n = name.length
  if (n === 1) return `1/${name}`
  if (n === 2) return `2/${name}`
  if (n === 3) return `3/${name[0]}/${name}`
  return `${name.slice(0, 2)}/${name.slice(2, 4)}/${name}`
}

const byName = new Map()
for (const pkg of packages) {
  if (!byName.has(pkg.name)) byName.set(pkg.name, [])
  byName.get(pkg.name).push(pkg)
}

const names = [...byName.keys()]
let cursor = 0
const mismatches = []
const unreadable = []

async function worker() {
  while (cursor < names.length) {
    const name = names[cursor++]
    const versions = byName.get(name)
    try {
      const url = `https://index.crates.io/${indexPath(name)}`
      let text
      for (let attempt = 1; ; attempt++) {
        try {
          const response = await fetch(url, { signal: AbortSignal.timeout(60_000) })
          if (!response.ok) throw new Error(`HTTP ${response.status}`)
          text = await response.text()
          break
        } catch (error) {
          if (attempt >= 4) throw error
          await new Promise((resolve) => setTimeout(resolve, 2000 * attempt))
        }
      }
      const entries = new Map(
        text
          .split('\n')
          .filter(Boolean)
          .map((line) => JSON.parse(line))
          .map((entry) => [entry.vers, entry.cksum]),
      )
      for (const pkg of versions) {
        const expected = entries.get(pkg.version)
        if (expected === undefined) {
          unreadable.push(`${name} ${pkg.version} (not in the official index)`)
        } else if (expected !== pkg.checksum.replace(/^sha256:/, '')) {
          mismatches.push(`${name} ${pkg.version}: lock ${pkg.checksum} vs official ${expected}`)
        }
      }
    } catch (error) {
      unreadable.push(`${name}: ${error.message}`)
    }
    if ((cursor % 50) === 0) console.log(`checked ${cursor}/${names.length} crates`)
  }
}

await Promise.all(Array.from({ length: 12 }, worker))

console.log(`packages in lock: ${packages.length}, crates: ${names.length}`)
console.log(`mismatches: ${mismatches.length}`)
for (const line of mismatches) console.log(`  MISMATCH ${line}`)
console.log(`could not verify: ${unreadable.length}`)
for (const line of unreadable) console.log(`  UNVERIFIED ${line}`)

process.exit(mismatches.length > 0 || unreadable.length > 0 ? 1 : 0)
