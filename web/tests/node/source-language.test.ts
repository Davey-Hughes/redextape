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
        "a top-level item is a `let` or a `type`: write the program's value as `let main = …`",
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

/**
 * **THE CURRYING MODE CROSSES AFTER THE LANGUAGE, AND ONLY ML-LIKE SOURCE READS IT.** R1 passes `add` where a function
 * of one argument is expected and calls it with two: clean curried, refused all at once. An export that dropped its
 * trailing mode would build R1 a session in every mode.
 */
describe('an ML-like currying mode', () => {
  const r1 = 'let apply1 g = g 1 let add a b = a + b let main = apply1 add 2'
  const arity = ['this function takes 1 argument(s) but 2 were supplied']
  const example = (file: string) =>
    readFileSync(fileURLToPath(new URL(`../../src/examples/${file}`, import.meta.url)), 'utf8')
  const capped = (src: string, language: string, currying?: string) =>
    compileWithCaps(src, 'unary', null, 1000, undefined, undefined, undefined, language, currying) as Compiled

  it('refuses R1 all at once through compile, compileWithCaps and analyze, and runs it curried', () => {
    for (const compiled of [
      compile(r1, 'unary', null, 'redextape_ml', 'all-at-once') as Compiled,
      capped(r1, 'redextape_ml', 'all-at-once'),
    ]) {
      expect(compiled.diagnostics.map((d) => d.message)).toEqual(arity)
      expect(compiled.session).toBe(null)
    }
    expect((analyze(r1, 'redextape_ml', 'all-at-once') as { message: string }[]).map((d) => d.message)).toEqual(arity)
    for (const currying of ['curried', undefined]) {
      const compiled = compile(r1, 'unary', null, 'redextape_ml', currying) as Compiled
      expect(compiled.diagnostics).toEqual([])
      expect(compiled.session?.evaluate()).toEqual({ Value: { text: '3' } })
      compiled.session?.free()
      expect(analyze(r1, 'redextape_ml', currying)).toEqual([])
    }
  })

  it('says whether a session was lowered curried', () => {
    const mapFold = example('map-fold.rxml')
    for (const [currying, want] of [
      [undefined, true],
      ['curried', true],
      ['all-at-once', false],
    ] as const) {
      const session = capped(mapFold, 'redextape_ml', currying).session
      expect(session?.loweredCurried()).toBe(want)
      session?.free()
    }
    for (const [src, language] of [
      [example('fact.rxml'), 'redextape_ml'],
      [example('map-fold.rxc'), 'redextape_c'],
      [example('map-fold.rxt'), 'redextape'],
    ] as const) {
      for (const currying of [undefined, 'curried', 'all-at-once']) {
        const session = capped(src, language, currying).session
        expect(session?.loweredCurried(), `${language} ${currying}`).toBe(false)
        session?.free()
      }
    }
  })

  it('throws for a mode it does not know, as an unknown language does', () => {
    expect(() => compile('1 + 2', 'unary', null, 'redextape', 'sideways')).toThrow('unknown currying "sideways"')
    expect(() => capped('1 + 2', 'redextape', 'sideways')).toThrow('unknown currying "sideways"')
    expect(() => analyze('1 + 2', 'redextape', 'sideways')).toThrow('unknown currying "sideways"')
  })
})
