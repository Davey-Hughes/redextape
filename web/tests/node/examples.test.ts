import { readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { EXAMPLE_ENCODINGS, EXAMPLES, FIRST_LOAD, pickedProgram } from '../../src/examples'
import { LEGS } from '../../src/legs'

/**
 * The examples' manifest (Plan 7 part 6a spec §8's node row): every file served and served whole, one entry per id,
 * the first-load example among them, and an outcome for every leg. What each example DOES is the browser tier's
 * `examples.test.ts`, which runs them.
 */

const DIR = fileURLToPath(new URL('../../src/examples/', import.meta.url))

describe('the examples manifest', () => {
  it('serves every file in src/examples, and nothing that is not one', () => {
    const files = readdirSync(DIR)
      .filter((f) => f.endsWith('.rxt'))
      .map((f) => f.slice(0, -'.rxt'.length))
    expect(files.length).toBe(8)
    expect(EXAMPLES.map((e) => e.id).sort()).toEqual(files.sort())
  })

  it('serves each file as the file holds it', () => {
    for (const e of EXAMPLES) expect(e.text, e.id).toBe(readFileSync(`${DIR}${e.id}.rxt`, 'utf8'))
  })

  it('names each example once, by id and by title', () => {
    expect(new Set(EXAMPLES.map((e) => e.id)).size).toBe(EXAMPLES.length)
    expect(new Set(EXAMPLES.map((e) => e.title)).size).toBe(EXAMPLES.length)
  })

  it('opens a first visit on an entry of the menu: sum_to(5)', () => {
    expect(EXAMPLES).toContain(FIRST_LOAD)
    expect(FIRST_LOAD.id).toBe('sum-to')
  })

  it('declares how every leg of every example stops, under each encoding', () => {
    for (const e of EXAMPLES) {
      expect(Object.keys(e.outcomes).sort(), e.id).toEqual([...EXAMPLE_ENCODINGS].sort())
      for (const encoding of EXAMPLE_ENCODINGS) {
        const outcomes = e.outcomes[encoding]
        expect(Object.keys(outcomes).sort(), `${e.id} ${encoding}`).toEqual([...LEGS].sort())
        for (const leg of LEGS)
          expect(['ended', 'unfinished', 'declined'], `${e.id} ${encoding} ${leg}`).toContain(outcomes[leg])
      }
    }
  })

  /**
   * **ONLY THE TM LEG TAKES AN ENCODING**: λ and rxm compile without one, and clif from rxm's program, so a manifest
   * that gave either of them a different outcome under another encoding would declare what no run can show.
   */
  it('gives every leg but the TM the same outcome under each encoding', () => {
    for (const e of EXAMPLES)
      for (const leg of LEGS.filter((l) => l !== 'tm'))
        expect(new Set(EXAMPLE_ENCODINGS.map((encoding) => e.outcomes[encoding][leg])).size, `${e.id} ${leg}`).toBe(1)
  })

  /** The two factorials stand together, the smaller first (spec §4.1's note of 2026-11-30). */
  it('lists fact(12) right after fact(4)', () => {
    const ids = EXAMPLES.map((e) => e.id)
    expect(ids.indexOf('fact-12'), ids.join(' ')).toBe(ids.indexOf('fact') + 1)
  })

  it('describes each example in one line', () => {
    for (const e of EXAMPLES) {
      expect(e.title, e.id).not.toBe('')
      expect(e.description, e.id).not.toBe('')
      expect(e.description, e.id).not.toContain('\n')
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
    const now = { text: 'let x = 40; x + 2', encoding, width: null, listing: 'as-built', ...ASM_DEFAULTS } as const
    expect(pickedProgram(fact12, now)).toEqual({ ...now, text: fact12.text })
  })

  it('puts the width back to auto and the listing back as built', () => {
    const picked = pickedProgram(fact12, {
      text: '1',
      encoding: 'unary',
      width: 32,
      listing: 'optimised',
      ...ASM_DEFAULTS,
    })
    expect({ width: picked.width, listing: picked.listing }).toEqual({ width: null, listing: 'as-built' })
  })

  it('puts the asm view back on x86-64 and as built', () => {
    const picked = pickedProgram(fact12, {
      text: '1',
      encoding: 'unary',
      width: null,
      listing: 'as-built',
      asmTarget: 'arm64',
      asmListing: 'optimised',
    })
    expect({ asmTarget: picked.asmTarget, asmListing: picked.asmListing }).toEqual(ASM_DEFAULTS)
  })
})
