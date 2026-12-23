import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'

/**
 * **THE DEFUNCTIONALIZER STAYS A FUNCTION OF ITS OWN IN `pkg/`, BECAUSE V8 TIERS A HOT FUNCTION UP WHOLE**: inside the
 * lowering every rxm and TM leg runs (`Prepared::lower`), or inside an export the app lowers through, it would have the
 * first compile in a fresh worker share its CPU with a background TurboFan job over all of it. The release module keeps
 * no `name` section to find the function by, so this reads body sizes.
 *
 * **THE SIZES DO NOT SHOW A LOST `--no-inline=` ENTRY** in the wasm crate's Cargo.toml, nor one that matches nothing.
 * Either alone puts the defunctionalizer into `lower_program_mapped`: one function of about the same size, still apart,
 * and every case passes. A case fails once that function is inside `Prepared::lower` or one of `LOWERS`.
 */

const WASM = fileURLToPath(new URL('../../../pkg/redextape_wasm_bg.wasm', import.meta.url))

/** The exports the session worker lowers a program through, by the names the module gives them. */
const LOWERS = ['session_ensureRxmFor', 'session_ensureTm']

/**
 * The defunctionalizer's size is between these two, alone or inside `lower_program_mapped`, and every other function's
 * is under the first, the largest of them `Prepared::lower`, which is past the second with the defunctionalizer inside
 * it.
 */
const FLOOR = 67_000
const CEILING = 110_000

const LOST =
  'Then the `--no-inline=` entry in the wasm crate’s Cargo.toml has stopped working, which these sizes show only once `lower_program_mapped` has one call left'

/**
 * Each function body's size in bytes by function index, each function export's index by name, and whether the module
 * has a `name` section.
 */
function layout(bytes: Buffer<ArrayBuffer>): {
  bodies: Map<number, number>
  exports: Map<string, number>
  named: boolean
} {
  const imported = WebAssembly.Module.imports(new WebAssembly.Module(bytes)).filter((i) => i.kind === 'function')
  let at = 8
  const next = (): number => {
    const byte = bytes[at]
    if (byte === undefined) throw new Error(`pkg/'s module ends inside a section, at byte ${at}`)
    at += 1
    return byte
  }
  const u32 = (): number => {
    let value = 0
    for (let shift = 0; ; shift += 7) {
      const byte = next()
      value += (byte & 0x7f) * 2 ** shift
      if (byte < 0x80) return value
    }
  }
  const name = (): string => {
    const length = u32()
    at += length
    return bytes.toString('utf8', at - length, at)
  }
  const bodies = new Map<number, number>()
  const exports = new Map<string, number>()
  let named = false
  while (at < bytes.length) {
    const id = next()
    const size = u32()
    const end = at + size
    if (id === 0 && name() === 'name') named = true
    if (id === 7) {
      for (let n = u32(); n > 0; n -= 1) {
        const key = name()
        const kind = next()
        const index = u32()
        if (kind === 0) exports.set(key, index)
      }
    }
    if (id === 10) {
      const count = u32()
      for (let k = 0; k < count; k += 1) {
        const body = u32()
        bodies.set(imported.length + k, body)
        at += body
      }
    }
    at = end
  }
  return { bodies, exports, named }
}

describe('the built wasm', () => {
  const { bodies, exports, named } = layout(readFileSync(WASM))

  it.each(LOWERS)('keeps the defunctionalizer out of the `%s` export', (name) => {
    const size = bodies.get(exports.get(name) ?? -1)
    expect(size, `pkg/ has no \`${name}\` export`).toBeDefined()
    expect(size, `is \`defunc_mapped\` inside \`${name}\`? ${LOST}`).toBeLessThan(FLOOR)
  })

  // The sizes are `wasm-opt`'s. A dev build runs no `wasm-opt`, which is why it keeps its `name` section.
  it.skipIf(named)('has the defunctionalizer apart from the shared lowering, and no other function its size', () => {
    const past = [...bodies.values()].filter((size) => size >= FLOOR)
    expect(
      past,
      'one function at or past FLOOR, the one that holds the defunctionalizer: move FLOOR if its size or another’s has',
    ).toHaveLength(1)
    expect(past[0], `is \`defunc_mapped\` inside \`Prepared::lower\`? ${LOST}`).toBeLessThan(CEILING)
  })
})
