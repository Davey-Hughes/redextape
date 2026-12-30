import { readdirSync, readFileSync, statSync, utimesSync, writeFileSync } from 'node:fs'
import { extname, join } from 'node:path'
import { gzipSync } from 'node:zlib'

const compressible = new Set(['.wasm', '.js', '.css', '.html', '.json', '.svg'])

function precompress(directory: string): void {
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    const path = join(directory, entry.name)
    if (entry.isDirectory()) {
      precompress(path)
    } else if (entry.isFile() && compressible.has(extname(entry.name))) {
      const { atime, mtime } = statSync(path)
      const sibling = `${path}.gz`
      writeFileSync(sibling, gzipSync(readFileSync(path), { level: 9 }))
      utimesSync(sibling, atime, mtime)
    }
  }
}

const directory = process.argv[2]
if (!directory) {
  throw new Error('Usage: node scripts/precompress.ts <output directory>')
}
precompress(directory)
