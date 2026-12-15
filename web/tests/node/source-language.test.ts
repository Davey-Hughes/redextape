import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, describe, expect, it } from 'vitest'
import { analyze, compile, compileWithCaps, initSync, type Session } from '../../../pkg/redextape_wasm.js'

/**
 * **THE SOURCE LANGUAGE CROSSES THE BOUNDARY AS AN LSP ID.** `1 + 2` is valid redextape, so an error for it under
 * `redextape_c` or `redextape_ml` can only come from that language's own front-end: an export that dropped its language
 * would build a session here instead. `[1; 2]` reads as one element in redextape, so a session that printed its value
 * as `[1; 2]` both parsed and printed it as ML.
 */

const pkg = (file: string) => readFileSync(fileURLToPath(new URL(`../../../pkg/${file}`, import.meta.url)))

beforeAll(() => {
  initSync({ module: pkg('redextape_wasm_bg.wasm') })
})

type Compiled = { diagnostics: { message: string }[]; session: Session | null }

describe('a source language named by its LSP id', () => {
  for (const [id, label, messages] of [
    ['redextape_c', 'C-like', ['expected a function, found `1`', 'the program has no `main` function']],
    [
      'redextape_ml',
      'ML-like',
      [
        "a top-level item is a `let`: write the program's value as `let main = …`",
        'an ML-like program ends with `let main = …`, which it lacks',
      ],
    ],
  ] as const) {
    it(`compiles, compiles with caps and analyzes ${id} through its own ${label} front-end`, () => {
      const compiled = compile('1 + 2', 'unary', null, id) as Compiled
      expect(compiled.session).toBe(null)
      expect(compiled.diagnostics.map((d) => d.message)).toEqual(messages)
      const capped = compileWithCaps('1 + 2', 'unary', null, 1000, undefined, undefined, undefined, id) as Compiled
      expect(capped.session).toBe(null)
      expect(capped.diagnostics.map((d) => d.message)).toEqual(messages)
      const analyzed = analyze('1 + 2', id) as { message: string }[]
      expect(analyzed.map((d) => d.message)).toEqual(messages)
    })
  }

  it('runs a C-like program and prints its list as C writes one', () => {
    const countdown = readFileSync(fileURLToPath(new URL('../../src/examples/countdown.rxc', import.meta.url)), 'utf8')
    const compiled = compile(countdown, 'unary', null, 'redextape_c') as Compiled
    expect(compiled.diagnostics).toEqual([])
    expect(compiled.session?.evaluate()).toEqual({ Value: { text: '{4, 3, 2, 1}' } })
    compiled.session?.free()
  })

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

  it('compiles redextape_ml to a session whose reference value prints in ML spelling', () => {
    for (const compiled of [
      compile('let main = [1; 2]', 'unary', null, 'redextape_ml') as Compiled,
      compileWithCaps(
        'let main = [1; 2]',
        'unary',
        null,
        1000,
        undefined,
        undefined,
        undefined,
        'redextape_ml',
      ) as Compiled,
    ]) {
      expect(compiled.diagnostics).toEqual([])
      expect(compiled.session?.evaluate()).toEqual({ Value: { text: '[1; 2]' } })
      compiled.session?.free()
    }
    expect(analyze('let main = [1; 2]', 'redextape_ml')).toEqual([])
  })

  it('throws for an id that names no language, as an unknown encoding does', () => {
    expect(() => compile('1 + 2', 'unary', null, 'c')).toThrow('unknown language "c"')
    expect(() => compileWithCaps('1 + 2', 'unary', null, 1000, undefined, undefined, undefined, 'c')).toThrow(
      'unknown language "c"',
    )
    expect(() => analyze('1 + 2', 'c')).toThrow('unknown language "c"')
  })
})
