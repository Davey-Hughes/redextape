import { readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import {
  C_EXAMPLES,
  EXAMPLE_ENCODINGS,
  EXAMPLE_GROUPS,
  EXAMPLES,
  FIRST_LOAD,
  ML_EXAMPLES,
  pickedProgram,
} from '../../src/examples'
import { SYMBOLIC } from '../../src/flag-keys'
import { LEGS } from '../../src/legs'
import { EXTENSION_OF_LANGUAGE, LANGUAGE_IDS, type LanguageId } from '../../src/lsp-protocol'

/**
 * The examples' manifest (Plan 7 part 6a spec §8's node row): a list a language, each language's every file served and
 * served whole, one entry per id, the first-load example among them, and an outcome for every leg. What each example
 * DOES is the browser tier's `examples.test.ts`, which runs them.
 */

const DIR = fileURLToPath(new URL('../../src/examples/', import.meta.url))

/** How many files each language has, so that a directory read wrong, or a list emptied with it, cannot pass. */
const FILES: Record<LanguageId, number> = { redextape: 16, redextape_c: 9, redextape_ml: 11 }

const EVERY_EXAMPLE = EXAMPLE_GROUPS.flatMap(({ examples }) => examples)
/** An example's name in a failure: its file's, since an id repeats across the lists. */
const fileOf = (e: { readonly id: string; readonly language: LanguageId }): string =>
  `${e.id}.${EXTENSION_OF_LANGUAGE[e.language]}`

describe.each(EXAMPLE_GROUPS)('the $language examples', ({ language, examples }) => {
  it('are every file in src/examples of the language’s extension, and nothing that is not one', () => {
    const files = readdirSync(DIR).filter((f) => f.endsWith(`.${EXTENSION_OF_LANGUAGE[language]}`))
    expect(files.length).toBe(FILES[language])
    expect(examples.map(fileOf).sort()).toEqual(files.sort())
  })

  it('are each in the list’s language, with the text as its file holds it', () => {
    for (const e of examples) {
      expect(e.language, e.id).toBe(language)
      expect(e.text, e.id).toBe(readFileSync(`${DIR}${fileOf(e)}`, 'utf8'))
    }
  })

  it('are named once each, by id and by title', () => {
    expect(new Set(examples.map((e) => e.id)).size).toBe(examples.length)
    expect(new Set(examples.map((e) => e.title)).size).toBe(examples.length)
  })
})

describe('the examples manifest', () => {
  it('has a list for each language the app knows, in their order', () => {
    expect(EXAMPLE_GROUPS.map((g) => g.language)).toEqual([...LANGUAGE_IDS])
    expect(EXAMPLE_GROUPS.map((g) => g.examples)).toEqual([EXAMPLES, C_EXAMPLES, ML_EXAMPLES])
  })

  /** An id is the task, so one that redextape has no example of would be a task spelt another way. */
  it('gives every rxC and rxML example the id of a redextape one', () => {
    const tasks = EXAMPLES.map((e) => e.id)
    for (const e of [...C_EXAMPLES, ...ML_EXAMPLES]) expect(tasks, fileOf(e)).toContain(e.id)
  })

  it('opens a first visit on an entry of the menu: sum_to(5)', () => {
    expect(EXAMPLES).toContain(FIRST_LOAD)
    expect(FIRST_LOAD.id).toBe('sum-to')
  })

  it('declares how every leg of every example stops, under each encoding', () => {
    for (const e of EVERY_EXAMPLE) {
      expect(Object.keys(e.outcomes).sort(), fileOf(e)).toEqual([...EXAMPLE_ENCODINGS].sort())
      for (const encoding of EXAMPLE_ENCODINGS) {
        const outcomes = e.outcomes[encoding]
        expect(Object.keys(outcomes).sort(), `${fileOf(e)} ${encoding}`).toEqual([...LEGS].sort())
        for (const leg of LEGS)
          expect(['ended', 'unfinished', 'capped', 'declined'], `${fileOf(e)} ${encoding} ${leg}`).toContain(
            outcomes[leg],
          )
      }
    }
  })

  /**
   * **ONLY THE TM LEG TAKES AN ENCODING**: λ and rxm compile without one, and clif from rxm's program, so a manifest
   * that gave either of them a different outcome under another encoding would declare what no run can show.
   */
  it('gives every leg but the TM the same outcome under each encoding', () => {
    for (const e of EVERY_EXAMPLE)
      for (const leg of LEGS.filter((l) => l !== 'tm'))
        expect(
          new Set(EXAMPLE_ENCODINGS.map((encoding) => e.outcomes[encoding][leg])).size,
          `${fileOf(e)} ${leg}`,
        ).toBe(1)
  })

  /** Its cells hold whole numbers, so no value is too wide for it, and a run of it is short (spec, *Web*). */
  it('ends the TM leg of every example under symbolic', () => {
    for (const e of EVERY_EXAMPLE) expect(e.outcomes[SYMBOLIC].tm, fileOf(e)).toBe('ended')
  })

  /** The two factorials stand together, the smaller first (spec §4.1's note of 2026-11-30). */
  it('lists fact(12) right after fact(4)', () => {
    const ids = EXAMPLES.map((e) => e.id)
    expect(ids.indexOf('fact-12'), ids.join(' ')).toBe(ids.indexOf('fact') + 1)
  })

  it('describes each example in one line', () => {
    for (const e of EVERY_EXAMPLE) {
      expect(e.title, fileOf(e)).not.toBe('')
      expect(e.description, fileOf(e)).not.toBe('')
      expect(e.description, fileOf(e)).not.toContain('\n')
    }
  })
})

describe('a pick', () => {
  const fact12 = EXAMPLES.find((e) => e.id === 'fact-12')
  if (fact12 === undefined) throw new Error('no fact(12) in the manifest')
  /** The asm view's target and listing a pick puts back, which the manifest's outcomes hold on. */
  const ASM_DEFAULTS = { asmTarget: 'x86-64', asmListing: 'as-built' } as const

  /** A pick keeps the encoding in force (spec §4.5's note of 2026-11-30). */
  it.each(EXAMPLE_ENCODINGS)('keeps the program’s encoding, %s', (encoding) => {
    const now = {
      text: 'let x = 40; x + 2',
      language: 'redextape',
      currying: 'curried',
      encoding,
      width: null,
      listing: 'as-built',
      ...ASM_DEFAULTS,
    } as const
    expect(pickedProgram(fact12, now)).toEqual({ ...now, text: fact12.text })
  })

  /** Both ways, so a pick that kept the program's language, or always set one, fails. */
  it('sets the example’s language, whatever the program’s was', () => {
    const now = {
      text: '1',
      currying: 'curried',
      encoding: 'unary',
      width: null,
      listing: 'as-built',
      ...ASM_DEFAULTS,
    } as const
    for (const language of LANGUAGE_IDS)
      for (const { language: wanted, examples } of EXAMPLE_GROUPS)
        for (const e of examples)
          expect(pickedProgram(e, { ...now, language }), `${fileOf(e)} over ${language}`).toEqual({
            ...now,
            text: e.text,
            language: wanted,
          })
  })

  /** In every language, rxML's own among them: the manifest's outcomes hold curried. */
  it('opens curried from all at once', () => {
    const now = {
      text: 'let main = 1',
      language: 'redextape_ml',
      currying: 'all-at-once',
      encoding: 'unary',
      width: null,
      listing: 'as-built',
      ...ASM_DEFAULTS,
    } as const
    for (const e of EVERY_EXAMPLE) expect(pickedProgram(e, now).currying, fileOf(e)).toBe('curried')
  })

  it('puts the width back to auto and the listing back as built', () => {
    const picked = pickedProgram(fact12, {
      text: '1',
      language: 'redextape_c',
      currying: 'curried',
      encoding: 'unary',
      width: 32,
      listing: 'optimized',
      ...ASM_DEFAULTS,
    })
    expect({ width: picked.width, listing: picked.listing }).toEqual({ width: null, listing: 'as-built' })
  })

  it('puts the asm view back on x86-64 and as built', () => {
    const picked = pickedProgram(fact12, {
      text: '1',
      language: 'redextape_ml',
      currying: 'curried',
      encoding: 'unary',
      width: null,
      listing: 'as-built',
      asmTarget: 'arm64',
      asmListing: 'optimized',
    })
    expect({ asmTarget: picked.asmTarget, asmListing: picked.asmListing }).toEqual(ASM_DEFAULTS)
  })
})
