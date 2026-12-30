import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { gunzipSync } from 'node:zlib'
import { expect, test } from 'vitest'

const script = fileURLToPath(new URL('../../scripts/precompress.ts', import.meta.url))

test('writes gzip siblings for compressible files and leaves originals intact on repeat runs', () => {
  const output = mkdtempSync(join(tmpdir(), 'redextape-precompress-'))
  try {
    const nested = join(output, 'assets', 'nested')
    mkdirSync(nested, { recursive: true })
    const files = [
      ['module.wasm', Buffer.from([0, 97, 115, 109, 1, 0, 0, 0])],
      ['index.js', Buffer.from('export const answer = 42\n')],
      ['index.css', Buffer.from('body { color: black }\n')],
      ['page.html', Buffer.from('<!doctype html><title>redextape</title>')],
      ['data.json', Buffer.from('{"answer":42}')],
      ['icon.svg', Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"/>')],
    ] as const
    const font = Buffer.from([119, 79, 70, 50])
    for (const [name, original] of files) {
      writeFileSync(join(nested, name), original)
    }
    writeFileSync(join(nested, 'font.woff2'), font)

    const expected = [...files.flatMap(([name]) => [name, `${name}.gz`]), 'font.woff2'].sort()
    for (const run of [1, 2]) {
      execFileSync(process.execPath, [script, output])
      expect(readdirSync(nested).sort(), `run ${run}`).toEqual(expected)
      for (const [name, original] of files) {
        expect(readFileSync(join(nested, name))).toEqual(original)
        const compressed = readFileSync(join(nested, `${name}.gz`))
        expect(gunzipSync(compressed)).toEqual(original)
      }
      expect(readFileSync(join(nested, 'font.woff2'))).toEqual(font)
    }
  } finally {
    rmSync(output, { recursive: true, force: true })
  }
})
