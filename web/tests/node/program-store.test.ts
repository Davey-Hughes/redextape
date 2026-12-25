import { describe, expect, it } from 'vitest'
import { CURRYING_MODES, LANGUAGE_IDS } from '../../src/lsp-protocol'
import {
  forgetCopies,
  PROGRAM_VERSION,
  parseProgram,
  type StoredProgram,
  serializeProgram,
} from '../../src/program-store'
import { hostileStorage, memoryStorage } from './storage-fixture'

/** The encodings `main.ts` hands in, as `encodings()` lists them today. */
const ENCODINGS = ['unary', 'binary', 'symbolic']

/** The widths `main.ts` hands in, as `fieldWidths()` lists them today. */
const WIDTHS = Array.from({ length: 64 }, (_, i) => i + 1)

const PROGRAM: StoredProgram = {
  text: 'let x = 40;\nx + 2\n',
  language: 'redextape',
  currying: 'curried',
  encoding: 'binary',
  width: null,
  listing: 'as-built',
  asmTarget: 'x86-64',
  asmListing: 'as-built',
}

/** A raw value with `fields` merged over a valid one, at auto — the shape a hand-edit produces. */
const raw = (fields: Record<string, unknown>): string =>
  JSON.stringify({ version: PROGRAM_VERSION, text: PROGRAM.text, encoding: PROGRAM.encoding, ...fields })

describe('parseProgram', () => {
  it('round-trips a program: its text, whatever it holds, its encoding, its width and its listing', () => {
    expect(parseProgram(serializeProgram(PROGRAM), ENCODINGS, WIDTHS)).toEqual(PROGRAM)
    const odd: StoredProgram = {
      text: '',
      language: 'redextape',
      currying: 'curried',
      encoding: 'unary',
      width: null,
      listing: 'as-built',
      asmTarget: 'x86-64',
      asmListing: 'as-built',
    }
    expect(parseProgram(serializeProgram(odd), ENCODINGS, WIDTHS)).toEqual(odd)
    for (const width of [4, 8, 64]) {
      const pinned: StoredProgram = { ...PROGRAM, width }
      expect(parseProgram(serializeProgram(pinned), ENCODINGS, WIDTHS), `width ${width}`).toEqual(pinned)
    }
    const optimized: StoredProgram = { ...PROGRAM, width: 8, listing: 'optimized' }
    expect(parseProgram(serializeProgram(optimized), ENCODINGS, WIDTHS)).toEqual(optimized)
    const asmCustom: StoredProgram = { ...PROGRAM, asmTarget: 'arm64', asmListing: 'optimized' }
    expect(parseProgram(serializeProgram(asmCustom), ENCODINGS, WIDTHS)).toEqual(asmCustom)
  })

  it('writes version 1, the text and the encoding, and nothing else', () => {
    expect(JSON.parse(serializeProgram(PROGRAM))).toEqual({ version: 1, text: PROGRAM.text, encoding: 'binary' })
  })

  /**
   * **AN AUTO PROGRAM IS STORED WITH NO `width` KEY** (the TM width design, decision 14), so it is the version-1
   * payload every build at this version reads as this program: the literal is that payload. A width left out is
   * auto, as `null` is.
   */
  it('stores auto with no width key, and a pinned width beside the encoding', () => {
    const auto = '{"version":1,"text":"let x = 40;\\nx + 2\\n","encoding":"binary"}'
    expect(serializeProgram(PROGRAM)).toBe(auto)
    expect(serializeProgram({ text: PROGRAM.text, encoding: 'binary' })).toBe(auto)
    expect(serializeProgram({ ...PROGRAM, width: 8 })).toBe(
      '{"version":1,"text":"let x = 40;\\nx + 2\\n","encoding":"binary","width":8}',
    )
  })

  it('reads a program stored with no width as auto', () => {
    expect(parseProgram(raw({}), ENCODINGS, WIDTHS)).toStrictEqual(PROGRAM)
  })

  /**
   * **A PROGRAM AS BUILT IS STORED WITH NO `listing` KEY**, as auto is stored with no `width`, so it is the version-1
   * payload every build at this version reads as this program, and `PROGRAM_VERSION` stays 1. Optimized sits after the
   * width.
   */
  it('stores as built with no listing key, and optimized after the width', () => {
    expect(PROGRAM_VERSION).toBe(1)
    expect(serializeProgram(PROGRAM)).toBe('{"version":1,"text":"let x = 40;\\nx + 2\\n","encoding":"binary"}')
    expect(serializeProgram({ ...PROGRAM, listing: 'optimized' })).toBe(
      '{"version":1,"text":"let x = 40;\\nx + 2\\n","encoding":"binary","listing":"optimized"}',
    )
    expect(serializeProgram({ ...PROGRAM, width: 8, listing: 'optimized' })).toBe(
      '{"version":1,"text":"let x = 40;\\nx + 2\\n","encoding":"binary","width":8,"listing":"optimized"}',
    )
  })

  it('reads a program stored as optimized as optimized', () => {
    expect(parseProgram(raw({ listing: 'optimized' }), ENCODINGS, WIDTHS)).toStrictEqual({
      ...PROGRAM,
      listing: 'optimized',
    })
  })

  /**
   * **A PROGRAM STORED UNDER THE UK SPELLING STILL READS AS OPTIMIZED**: builds before the listing took US spelling
   * wrote `'optimised'`, and a tab's stored program must not fall back to as built over a rename. Stored again, it
   * is written under the US spelling.
   */
  it('reads a listing or asm listing stored as optimised as optimized, and stores it again as optimized', () => {
    const legacy = parseProgram(raw({ listing: 'optimised', asmListing: 'optimised' }), ENCODINGS, WIDTHS)
    expect(legacy).toStrictEqual({ ...PROGRAM, listing: 'optimized', asmListing: 'optimized' })
    for (const key of ['listing', 'asmListing'] as const) {
      const one = parseProgram(raw({ [key]: 'optimised' }), ENCODINGS, WIDTHS)
      expect(one, key).toStrictEqual({ ...PROGRAM, [key]: 'optimized' })
      expect(one && JSON.parse(serializeProgram(one)), key).toEqual({
        version: 1,
        text: PROGRAM.text,
        encoding: 'binary',
        [key]: 'optimized',
      })
    }
  })

  /**
   * **A LISTING IT DOES NOT KNOW READS AS BUILT, AND REFUSES NOTHING**, as a width it does not list reads as auto:
   * refusing the program would lose its text over a field that only says which listing its CLIF views show.
   */
  it('reads a listing it does not know, or none, as built, and keeps the text and the encoding', () => {
    expect(parseProgram(raw({}), ENCODINGS, WIDTHS)?.listing).toBe('as-built')
    for (const listing of [
      'sideways',
      'as built',
      'Optimized',
      'Optimised',
      null,
      true,
      1,
      ['optimized'],
      ['optimised'],
      { listing: 'optimized' },
      { listing: 'optimised' },
    ]) {
      expect(parseProgram(raw({ listing }), ENCODINGS, WIDTHS), JSON.stringify(listing)).toStrictEqual(PROGRAM)
    }
  })

  it('stores default asmTarget and asmListing with no keys, round-trips arm64/optimized, and falls back without rejection', () => {
    expect(JSON.parse(serializeProgram({ ...PROGRAM, asmTarget: 'x86-64', asmListing: 'as-built' }))).toEqual({
      version: 1,
      text: PROGRAM.text,
      encoding: 'binary',
    })
    expect(JSON.parse(serializeProgram({ ...PROGRAM, asmTarget: 'arm64', asmListing: 'optimized' }))).toEqual({
      version: 1,
      text: PROGRAM.text,
      encoding: 'binary',
      asmTarget: 'arm64',
      asmListing: 'optimized',
    })
    expect(parseProgram(raw({ asmTarget: 'arm64', asmListing: 'optimized' }), ENCODINGS, WIDTHS)).toStrictEqual({
      ...PROGRAM,
      asmTarget: 'arm64',
      asmListing: 'optimized',
    })
    for (const bad of [{ asmTarget: 'riscv64' }, { asmTarget: 42 }, { asmListing: 'sideways' }, { asmListing: null }]) {
      expect(parseProgram(raw(bad), ENCODINGS, WIDTHS), JSON.stringify(bad)).toStrictEqual(PROGRAM)
    }
  })

  /**
   * **A redextape PROGRAM IS STORED WITH NO `language` KEY**, as auto is stored with no `width`, so it is the version-1
   * payload every build at this version reads as this program. Another language sits after the encoding.
   */
  it('stores redextape with no language key, and another language after the encoding', () => {
    const written = '{"version":1,"text":"let x = 40;\\nx + 2\\n","encoding":"binary"}'
    const { language: _, ...unsaid } = PROGRAM
    expect(serializeProgram(unsaid)).toBe(written)
    expect(serializeProgram(PROGRAM)).toBe(written)
    expect(serializeProgram({ ...PROGRAM, language: 'redextape_c', width: 8 })).toBe(
      '{"version":1,"text":"let x = 40;\\nx + 2\\n","encoding":"binary","language":"redextape_c","width":8}',
    )
  })

  it('round-trips a program in each language', () => {
    for (const language of LANGUAGE_IDS) {
      const program: StoredProgram = { ...PROGRAM, language }
      expect(parseProgram(serializeProgram(program), ENCODINGS, WIDTHS), language).toStrictEqual(program)
    }
  })

  /**
   * **A LANGUAGE IT DOES NOT KNOW READS AS redextape, AND THE PROGRAM IS KEPT**: refusing it would lose the text, which
   * is the user's, over a name another build wrote.
   */
  it('reads a language it does not know, or none, as redextape, and keeps the text and the encoding', () => {
    for (const language of [undefined, 'redextape_hs', 'rxC', 'c', '', null, true, 1, ['redextape_c']]) {
      expect(parseProgram(raw({ language }), ENCODINGS, WIDTHS), JSON.stringify(language)).toStrictEqual(PROGRAM)
    }
  })

  /**
   * **A CURRIED PROGRAM IS STORED WITH NO `currying` KEY**, as auto is stored with no `width`, so it is the version-1
   * payload every build at this version reads as this program. All at once sits after the language.
   */
  it('stores curried with no currying key, and all at once after the language', () => {
    const { currying: _, ...unsaid } = PROGRAM
    for (const program of [PROGRAM, unsaid])
      expect(serializeProgram(program)).toBe('{"version":1,"text":"let x = 40;\\nx + 2\\n","encoding":"binary"}')
    expect(serializeProgram({ ...PROGRAM, language: 'redextape_ml', currying: 'all-at-once', width: 8 })).toBe(
      '{"version":1,"text":"let x = 40;\\nx + 2\\n","encoding":"binary","language":"redextape_ml",' +
        '"currying":"all-at-once","width":8}',
    )
  })

  it('round-trips an rxML program in each mode', () => {
    for (const currying of CURRYING_MODES) {
      const program: StoredProgram = { ...PROGRAM, language: 'redextape_ml', currying }
      expect(parseProgram(serializeProgram(program), ENCODINGS, WIDTHS), currying).toStrictEqual(program)
    }
  })

  /** For the width's reason: refusing the program would lose its text over a field that only says how it is lowered. */
  it('reads a mode it does not know, or none, as curried, and keeps the text, the language and the encoding', () => {
    for (const currying of [undefined, 'sideways', 'all at once', 'Curried', '', null, true, 1, ['all-at-once']])
      expect(
        parseProgram(raw({ language: 'redextape_ml', currying }), ENCODINGS, WIDTHS),
        JSON.stringify(currying),
      ).toStrictEqual({ ...PROGRAM, language: 'redextape_ml' })
  })

  /**
   * **A WIDTH IT DOES NOT LIST READS AS AUTO, AND THE PROGRAM IS KEPT** (decision 15): refusing it would lose the text
   * for a field a hand-edit or another build wrote. Only an integer `widths` lists is a width: wasm-bindgen's `u32`
   * glue would turn `16.7`, `2 ** 32 + 16` and `"8"` into widths before Rust's own check could refuse them.
   */
  it('reads a width it does not list as auto, and keeps the text and the encoding', () => {
    for (const width of [65, 0, -8, 16.7, 2 ** 32 + 16, '8', null, true, [8], { width: 8 }]) {
      expect(parseProgram(raw({ width }), ENCODINGS, WIDTHS), JSON.stringify(width)).toStrictEqual(PROGRAM)
    }
    // THE LIST IS THE ONE HANDED IN, NOT A RANGE OF ITS OWN: a width a build stops offering reads as auto.
    expect(parseProgram(raw({ width: 8 }), ENCODINGS, [4, 16])).toStrictEqual(PROGRAM)
  })

  it('answers null for nothing stored', () => {
    expect(parseProgram(null, ENCODINGS, WIDTHS)).toBeNull()
  })

  it('answers null for text that is not JSON, or JSON that is not an object', () => {
    expect(parseProgram('{"version": 1, "text"', ENCODINGS, WIDTHS)).toBeNull()
    expect(parseProgram('null', ENCODINGS, WIDTHS)).toBeNull()
    expect(parseProgram('"let x = 1"', ENCODINGS, WIDTHS)).toBeNull()
  })

  /**
   * **A JSON ARRAY IS NOT A PROGRAM**, and what refuses it is that it has no `version`: JSON gives an array no named
   * fields, so no array can reach a check past the version's, and a check of its own could not be told apart from it.
   */
  it('answers null for a JSON array, whatever it holds', () => {
    expect(parseProgram('[]', ENCODINGS, WIDTHS)).toBeNull()
    expect(
      parseProgram(JSON.stringify([PROGRAM_VERSION, PROGRAM.text, PROGRAM.encoding]), ENCODINGS, WIDTHS),
    ).toBeNull()
  })

  /**
   * **A FIELD IT DOES NOT KNOW IS DROPPED, NOT REFUSED.** Spec §4.3 lists what refuses a stored program, and an extra
   * field is not among them: a later shape bumps `version`, which refuses it, so an unknown field beside version 1 comes
   * from a hand-edit rather than a later version, and the program under it is still whole.
   */
  it('takes a program with fields it does not know, and drops them', () => {
    expect(parseProgram(raw({ at: 3, note: 'hand-edited' }), ENCODINGS, WIDTHS)).toStrictEqual(PROGRAM)
  })

  it('answers null for another version, or none', () => {
    expect(parseProgram(raw({ version: 2 }), ENCODINGS, WIDTHS)).toBeNull()
    expect(parseProgram(raw({ version: '1' }), ENCODINGS, WIDTHS)).toBeNull()
    expect(
      parseProgram(JSON.stringify({ text: PROGRAM.text, encoding: PROGRAM.encoding }), ENCODINGS, WIDTHS),
    ).toBeNull()
  })

  it('answers null for a text that is not a string', () => {
    expect(parseProgram(raw({ text: 42 }), ENCODINGS, WIDTHS)).toBeNull()
    expect(parseProgram(raw({ text: null }), ENCODINGS, WIDTHS)).toBeNull()
  })

  it('answers null for an encoding the build does not offer', () => {
    expect(parseProgram(raw({ encoding: 'ternary' }), ENCODINGS, WIDTHS)).toBeNull()
    expect(parseProgram(raw({ encoding: 1 }), ENCODINGS, WIDTHS)).toBeNull()
    expect(parseProgram(raw({ encoding: undefined }), ENCODINGS, WIDTHS)).toBeNull()
    // THE LIST IS THE ONE HANDED IN, NOT A LIST OF ITS OWN: an encoding a build stops offering is refused.
    expect(parseProgram(raw({}), ['unary'], WIDTHS)).toBeNull()
  })
})

describe('forgetCopies', () => {
  it('removes redextape.buffers and leaves every other key', () => {
    const store = memoryStorage({ 'redextape.buffers': '{}', 'redextape.program': 'p', 'redextape.layout': 'l' })
    forgetCopies(store)
    expect(store.getItem('redextape.buffers')).toBeNull()
    expect([store.getItem('redextape.program'), store.getItem('redextape.layout')]).toEqual(['p', 'l'])
  })

  it('returns quietly when the storage refuses', () => {
    expect(() => forgetCopies(hostileStorage())).not.toThrow()
  })
})
