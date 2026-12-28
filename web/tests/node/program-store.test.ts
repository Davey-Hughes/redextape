import { describe, expect, it } from 'vitest'
import { CURRYING_MODES, LANGUAGE_IDS } from '../../src/lsp-protocol'
import { VIEW_KINDS } from '../../src/panes'
import {
  forgetCopies,
  PROGRAM_VERSION,
  parseProgram,
  type StoredProgram,
  serializeProgramBesideFlags,
} from '../../src/program-store'
import { DEFAULT_LINE, isFlagKind, lineFromSettings } from '../../src/view-flags'
import { programBeforeFlags } from '../program-before-flags'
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
    expect(parseProgram(programBeforeFlags(PROGRAM), ENCODINGS, WIDTHS)).toEqual(PROGRAM)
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
    expect(parseProgram(programBeforeFlags(odd), ENCODINGS, WIDTHS)).toEqual(odd)
    for (const width of [4, 8, 64]) {
      const pinned: StoredProgram = { ...PROGRAM, width }
      expect(parseProgram(programBeforeFlags(pinned), ENCODINGS, WIDTHS), `width ${width}`).toEqual(pinned)
    }
    const optimized: StoredProgram = { ...PROGRAM, width: 8, listing: 'optimized' }
    expect(parseProgram(programBeforeFlags(optimized), ENCODINGS, WIDTHS)).toEqual(optimized)
    const asmCustom: StoredProgram = { ...PROGRAM, asmTarget: 'arm64', asmListing: 'optimized' }
    expect(parseProgram(programBeforeFlags(asmCustom), ENCODINGS, WIDTHS)).toEqual(asmCustom)
  })

  /** The literals are what the last such pages stored: a setting at its default had no key. */
  it('has old payloads to read here that are written as pages from before flags wrote them', () => {
    const written = '{"version":1,"text":"let x = 40;\\nx + 2\\n","encoding":"binary"'
    expect(programBeforeFlags(PROGRAM)).toBe(`${written}}`)
    const others = { width: 8, listing: 'optimized', asmTarget: 'arm64', asmListing: 'optimized' } as const
    expect(programBeforeFlags({ ...PROGRAM, language: 'redextape_ml', currying: 'all-at-once', ...others })).toBe(
      `${written},"language":"redextape_ml","currying":"all-at-once","width":8,"listing":"optimized",` +
        '"asmTarget":"arm64","asmListing":"optimized"}',
    )
  })

  it('reads a program stored with no width as auto', () => {
    expect(parseProgram(raw({}), ENCODINGS, WIDTHS)).toStrictEqual(PROGRAM)
  })

  it('reads a program stored as optimized as optimized', () => {
    expect(parseProgram(raw({ listing: 'optimized' }), ENCODINGS, WIDTHS)).toStrictEqual({
      ...PROGRAM,
      listing: 'optimized',
    })
  })

  /**
   * **A PROGRAM STORED UNDER THE UK SPELLING STILL READS AS OPTIMIZED**: builds before the listing took US spelling
   * wrote `'optimised'`, and a tab's stored program must not fall back to as built over a rename.
   */
  it('reads a listing or asm listing stored as optimised as optimized', () => {
    const legacy = parseProgram(raw({ listing: 'optimised', asmListing: 'optimised' }), ENCODINGS, WIDTHS)
    expect(legacy).toStrictEqual({ ...PROGRAM, listing: 'optimized', asmListing: 'optimized' })
    for (const key of ['listing', 'asmListing'] as const) {
      const one = parseProgram(raw({ [key]: 'optimised' }), ENCODINGS, WIDTHS)
      expect(one, key).toStrictEqual({ ...PROGRAM, [key]: 'optimized' })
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

  it('reads an asm target and an asm listing, and one it does not know as the default', () => {
    expect(parseProgram(raw({ asmTarget: 'arm64', asmListing: 'optimized' }), ENCODINGS, WIDTHS)).toStrictEqual({
      ...PROGRAM,
      asmTarget: 'arm64',
      asmListing: 'optimized',
    })
    for (const bad of [{ asmTarget: 'riscv64' }, { asmTarget: 42 }, { asmListing: 'sideways' }, { asmListing: null }]) {
      expect(parseProgram(raw(bad), ENCODINGS, WIDTHS), JSON.stringify(bad)).toStrictEqual(PROGRAM)
    }
  })

  it('round-trips a program in each language', () => {
    for (const language of LANGUAGE_IDS) {
      const program: StoredProgram = { ...PROGRAM, language }
      expect(parseProgram(programBeforeFlags(program), ENCODINGS, WIDTHS), language).toStrictEqual(program)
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

  it('round-trips an rxML program in each mode', () => {
    for (const currying of CURRYING_MODES) {
      const program: StoredProgram = { ...PROGRAM, language: 'redextape_ml', currying }
      expect(parseProgram(programBeforeFlags(program), ENCODINGS, WIDTHS), currying).toStrictEqual(program)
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

/** A program whose settings are the flags of the workspace beside it. */
describe('a program beside flags', () => {
  const { text } = PROGRAM
  const read = (raw: string) => parseProgram(raw, ENCODINGS, WIDTHS)

  it('is written with its language and currying, an encoding, the mark, and no other setting', () => {
    expect(serializeProgramBesideFlags(PROGRAM)).toBe(
      '{"version":1,"text":"let x = 40;\\nx + 2\\n","encoding":"binary","flags":true}',
    )
    expect(serializeProgramBesideFlags({ text, language: 'redextape_ml', currying: 'all-at-once' })).toBe(
      '{"version":1,"text":"let x = 40;\\nx + 2\\n","encoding":"binary","flags":true,"language":"redextape_ml",' +
        '"currying":"all-at-once"}',
    )
  })

  it('takes the place of one with all five settings, which still reads', () => {
    const settings = {
      encoding: 'unary',
      width: 8,
      listing: 'optimized',
      asmTarget: 'arm64',
      asmListing: 'optimized',
    } as const
    const old = read(raw(settings))
    expect(old).toStrictEqual({ ...PROGRAM, ...settings })
    expect(old && JSON.parse(serializeProgramBesideFlags(old))).toEqual({
      version: 1,
      text,
      encoding: 'binary',
      flags: true,
    })
  })

  it('reads back at settings that give every view its default line', () => {
    const back = read(serializeProgramBesideFlags({ text, language: 'redextape_ml', currying: 'all-at-once' }))
    if (back === null) throw new Error('the written program was refused')
    expect(back).toMatchObject({ text, language: 'redextape_ml', currying: 'all-at-once' })
    for (const kind of VIEW_KINDS.filter(isFlagKind))
      expect(lineFromSettings(kind, back), kind).toBe(DEFAULT_LINE[kind])
  })

  it('is told from an old one, whose encoding is its own', () => {
    for (const flags of [undefined, false, null, 'true', 1, {}]) {
      const old = read(raw({ flags }))
      expect(old, JSON.stringify(flags)).toStrictEqual(PROGRAM)
      expect(old && lineFromSettings('tm', old), JSON.stringify(flags)).toBe('--encoding binary')
    }
  })

  it('has no setting of its own, whatever is stored beside the mark', () => {
    const marked = read(serializeProgramBesideFlags(PROGRAM))
    for (const stray of [{ encoding: 'unary', width: 8, asmTarget: 'arm64' }, { encoding: 'ternary' }, { encoding: 1 }])
      expect(read(raw({ flags: true, ...stray })), JSON.stringify(stray)).toStrictEqual(marked)
  })

  /**
   * How a page that knows no flags, nor the symbolic machine, reads a stored program: by the keys it knows, so the mark
   * says nothing to it.
   */
  const readBeforeFlags = (raw: string): StoredProgram | null => {
    const { version, text, encoding, ...rest } = JSON.parse(raw)
    if (version !== 1 || typeof text !== 'string' || !['unary', 'binary'].includes(encoding)) return null
    return {
      text,
      language: rest.language ?? 'redextape',
      currying: rest.currying ?? 'curried',
      encoding,
      width: rest.width ?? null,
      listing: rest.listing ?? 'as-built',
      asmTarget: rest.asmTarget ?? 'x86-64',
      asmListing: rest.asmListing ?? 'as-built',
    }
  }

  it('is one that the old rules, as written here, read as they do without the mark', () => {
    const ml = { ...PROGRAM, language: 'redextape_ml', currying: 'all-at-once' } as const
    for (const program of [PROGRAM, ml]) {
      const { flags, ...unmarked } = JSON.parse(serializeProgramBesideFlags(program))
      expect(flags, 'precondition: the mark').toBe(true)
      expect(readBeforeFlags(JSON.stringify({ ...unmarked, flags }))).toStrictEqual(program)
      expect(readBeforeFlags(JSON.stringify(unmarked))).toStrictEqual(program)
    }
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
