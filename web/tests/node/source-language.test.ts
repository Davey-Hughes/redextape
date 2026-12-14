import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, describe, expect, it } from 'vitest'
import { analyze, compile, compileWithCaps, initSync, type Session } from '../../../pkg/redextape_wasm.js'

/**
 * **THE SOURCE LANGUAGE CROSSES THE BOUNDARY AS AN LSP ID.** `1 + 2` is valid redextape, so an error for it under
 * `redextape_c` or `redextape_ml` can only come from that language's own front-end: an export that dropped its language
 * would build a session here instead.
 */

const pkg = (file: string) => readFileSync(fileURLToPath(new URL(`../../../pkg/${file}`, import.meta.url)))

beforeAll(() => {
  initSync({ module: pkg('redextape_wasm_bg.wasm') })
})

type Compiled = { diagnostics: { message: string }[]; session: Session | null }

describe('a source language named by its LSP id', () => {
  for (const [id, label] of [
    ['redextape_c', 'C-like'],
    ['redextape_ml', 'ML-like'],
  ] as const) {
    it(`compiles, compiles with caps and analyzes ${id} through its own front-end`, () => {
      const message = `the ${label} front-end is not in this build yet`
      const compiled = compile('1 + 2', 'unary', null, id) as Compiled
      expect(compiled.session).toBe(null)
      expect(compiled.diagnostics.map((d) => d.message)).toEqual([message])
      const capped = compileWithCaps('1 + 2', 'unary', null, 1000, undefined, undefined, undefined, id) as Compiled
      expect(capped.session).toBe(null)
      expect(capped.diagnostics.map((d) => d.message)).toEqual([message])
      const analyzed = analyze('1 + 2', id) as { message: string }[]
      expect(analyzed.map((d) => d.message)).toEqual([message])
    })
  }

  for (const id of ['redextape', undefined]) {
    it(`builds a session for ${id ?? 'no id'}`, () => {
      const compiled = compile('1 + 2', 'unary', null, id) as Compiled
      expect(compiled.diagnostics).toEqual([])
      expect(compiled.session).not.toBe(null)
      compiled.session?.free()
      const capped = compileWithCaps('1 + 2', 'unary', null, 1000, undefined, undefined, undefined, id) as Compiled
      expect(capped.diagnostics).toEqual([])
      expect(capped.session).not.toBe(null)
      capped.session?.free()
      expect(analyze('1 + 2', id)).toEqual([])
    })
  }

  it('throws for an id that names no language, as an unknown encoding does', () => {
    expect(() => compile('1 + 2', 'unary', null, 'c')).toThrow('unknown language "c"')
    expect(() => compileWithCaps('1 + 2', 'unary', null, 1000, undefined, undefined, undefined, 'c')).toThrow(
      'unknown language "c"',
    )
    expect(() => analyze('1 + 2', 'c')).toThrow('unknown language "c"')
  })
})
