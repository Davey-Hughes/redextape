import { describe, expect, it } from 'vitest'
import { DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import { DEFAULT_RXM_KEY, defaultAsmKey, defaultClifKey, defaultTmKey, LAMBDA_KEY } from '../../src/flag-keys'
import { ASM_ABSENT, CLIF_ABSENT } from '../../src/protocol'
import { type ProgramResult, programRows, programSegments } from '../../src/readout'
import { REMOVED_STEP_WORDS } from '../removed-wording'
import { rxmSnapshot } from './rxm-fixtures'

const TM_KEY = defaultTmKey('unary', null)
const CLIF_KEY = defaultClifKey('as-built')
const ASM_KEY = defaultAsmKey(DEFAULT_ASM_CONFIG)

const LAMBDA = {
  status: { available: true, reason: '', run: 'Ended' as const, node: null },
  state: { text: '42', step: 7, cut: null, owner: 'None' as const },
  value: { Value: { text: '42' } },
}
const RXM = rxmSnapshot('Ended')
const TM = {
  status: { available: true, reason: '', width: 8, total_steps: 2870, run: 'Halted' as const, node: null },
  value: { Value: { text: '42' } },
}

/** The generation every result below is for. */
const GEN = 3
/** The program's compile `gen`, as `replies.ts` stores its `result` reply. */
const result = (gen = GEN, pinned = false) =>
  ({
    kind: 'result',
    gen,
    legs: {
      [LAMBDA_KEY]: LAMBDA,
      [DEFAULT_RXM_KEY]: RXM,
      [TM_KEY]: TM,
      [CLIF_KEY]: CLIF_ABSENT,
      [ASM_KEY]: ASM_ABSENT,
    },
    pinned,
  }) as never
const segmentsOf = (r: ProgramResult | null) => programSegments(r).map((s) => s.text)
/** The strip for `result()`. */
const PLAIN = ['λ 42 · 7 reductions', 'rxm 42 · 55 instructions', 'TM 42 · 2,870 transitions · width 8']

describe('programSegments', () => {
  it('reads value and counts per leg, with no normal-form text', () => {
    expect(segmentsOf(result())).toEqual(PLAIN)
  })

  /**
   * **A PINNED WIDTH IS MARKED, IN THE STRIP AND IN THE INSPECTOR** (the TM width design, decision 23): with no TM
   * view open, nothing else on the page says the width was chosen rather than fitted.
   */
  it('marks a pinned TM width, and not auto’s', () => {
    const widthRow = (r: never) => programRows(r).find((row) => row.label === 'TM width')
    expect(segmentsOf(result(GEN, true))[2]).toBe('TM 42 · 2,870 transitions · width 8 (pinned)')
    expect(widthRow(result(GEN, true))?.value).toBe('8 cells (pinned)')
    expect(segmentsOf(result(GEN, false))[2]).toBe('TM 42 · 2,870 transitions · width 8')
    expect(widthRow(result(GEN, false))?.value).toBe('8 cells')
  })

  it('reads the width off the first TM key, wherever the result names it', () => {
    const at = (width: number) => ({ ...TM, status: { ...TM.status, width } })
    const strip = (tms: object) =>
      segmentsOf({
        kind: 'result',
        gen: GEN,
        legs: { [ASM_KEY]: RXM, [CLIF_KEY]: RXM, ...tms, [LAMBDA_KEY]: LAMBDA },
        pinned: false,
      } as never)
    const TM_BINARY = defaultTmKey('binary', null)
    expect(strip({ [TM_KEY]: at(8) }).map((text) => text.split(' ')[0])).toEqual(['λ', 'TM', 'clif', 'asm'])
    expect(strip({ [TM_KEY]: at(8) })[1]).toMatch(/ · width 8$/)
    expect(strip({ [TM_BINARY]: at(4), [TM_KEY]: at(8) })[1]).toMatch(/ · width 4$/)
    expect(strip({ [TM_KEY]: at(8), [TM_BINARY]: at(4) })[1]).toMatch(/ · width 8$/)
  })

  it('says a program that does not compile, and how many errors', () => {
    const s = segmentsOf({
      kind: 'no-session',
      diagnostics: [{ severity: 'Error' }, { severity: 'Warning' }],
    } as never)
    expect(s).toEqual(['not compiled — 1 error'])
  })

  /**
   * **CLIF HAS A SEGMENT ONLY WHILE ITS LEG HAS ROWS**: none while no stepper is built (`PLAIN`, beside `CLIF_ABSENT`),
   * and the rxm leg's words under CLIF's name once one runs.
   */
  it('gives the CLIF and asm legs a segment only while each has rows, in the rxm leg’s words', () => {
    const r = {
      kind: 'result',
      gen: GEN,
      legs: { [LAMBDA_KEY]: LAMBDA, [DEFAULT_RXM_KEY]: RXM, [TM_KEY]: TM, [CLIF_KEY]: RXM, [ASM_KEY]: RXM },
      pinned: false,
    }
    expect(segmentsOf(r as never)).toEqual([...PLAIN, 'clif 42 · 55 instructions', 'asm 42 · 55 instructions'])
  })

  it('says nothing for a leg that was declined but its reason', () => {
    const declined = { status: { ...TM.status, available: false, reason: 'no TM for this program' }, value: null }
    const r = {
      kind: 'result',
      gen: GEN,
      legs: {
        [LAMBDA_KEY]: LAMBDA,
        [DEFAULT_RXM_KEY]: RXM,
        [TM_KEY]: declined,
        [CLIF_KEY]: CLIF_ABSENT,
        [ASM_KEY]: ASM_ABSENT,
      },
    } as never
    expect(segmentsOf(r)[2]).toBe('TM declined — no TM for this program')
    expect(programRows(r).filter((row) => row.label.startsWith('TM'))).toEqual([
      { label: 'TM declined', value: 'no TM for this program' },
    ])
  })

  /**
   * **THE READOUT SAYS NOTHING OF RECORDING** (hidden-recording spec G2): over runs still going and runs at their cap,
   * no leg has a `recording` row, and no row reads a removed word.
   */
  it('gives no leg a recording row, over runs still going and at their cap', () => {
    const going = rxmSnapshot('Running')
    const legs = {
      [LAMBDA_KEY]: { ...LAMBDA, status: { ...LAMBDA.status, run: 'Running' as const }, value: 'Unfinished' },
      [DEFAULT_RXM_KEY]: { status: { ...going.status, total_steps: 40_000 }, value: 'Unfinished' },
      [TM_KEY]: { ...TM, value: 'Unfinished' },
      [CLIF_KEY]: {
        status: { ...going.status, run: 'Capped', cap: 'Steps', total_steps: 5_000_000 },
        value: 'Unfinished',
      },
      [ASM_KEY]: {
        status: { ...going.status, run: 'Capped', cap: 'Steps', total_steps: 5_000_000 },
        value: 'Unfinished',
      },
    }
    const rows = programRows({ kind: 'result', gen: GEN, legs, pinned: false } as never)
    expect(rows.filter((r) => r.label.endsWith('recording'))).toEqual([])
    const read = [...rows.map((r) => r.value), ...segmentsOf({ kind: 'result', gen: GEN, legs } as never)]
    expect(read.filter((text) => REMOVED_STEP_WORDS.some((w) => text.includes(w)))).toEqual([])
  })
})

/**
 * **WHAT TO DO WHEN A CURRIED PROGRAM'S TM STOPS AT A CAP**, at the end of the TM's segment in the strip and of the
 * inspector's rows: for that program alone, for that leg alone, and only while its line says so.
 */
describe('the hint on a curried TM stopped at a cap', () => {
  const HINT = 'curried — try “all at once”'
  const WHOLE = `${HINT} in the source view’s ⋯`
  const CAP = 5_000_000
  const CAPPED_TM = { status: { ...TM.status, total_steps: CAP, run: 'Running' as const }, value: 'Unfinished' }
  const CAPPED_RXM = {
    status: { ...RXM.status, run: 'Capped' as const, cap: 'Steps' as const, total_steps: CAP },
    value: 'Unfinished',
  }
  /** A program lowered curried, its TM stopped at compile's cap and its clif leg shown, but for `legs`. */
  const curried = (legs: object = {}, flag = true) =>
    ({
      kind: 'result',
      gen: GEN,
      legs: {
        [LAMBDA_KEY]: LAMBDA,
        [DEFAULT_RXM_KEY]: RXM,
        [TM_KEY]: CAPPED_TM,
        [CLIF_KEY]: RXM,
        [ASM_KEY]: ASM_ABSENT,
        ...legs,
      },
      pinned: false,
      curried: flag,
      rxmCompiled: null,
    }) as never
  /** Whether each readout has the hint, which is in both or in neither. */
  const hinted = (r: never): boolean => {
    const strip = programSegments(r).some((s) => s.text.includes('curried'))
    expect(programSegments(r).some((s) => s.title.includes('curried'))).toBe(strip)
    expect(programRows(r).some((row) => row.value.includes('curried'))).toBe(strip)
    return strip
  }

  it('ends the TM’s segment, and is whole in its tooltip', () => {
    const text = 'TM not finished · stopped after 5,000,000 transitions at a cap · width 8'
    expect(programSegments(curried())).toEqual([
      { text: 'λ 42 · 7 reductions', title: 'λ 42 · 7 reductions' },
      { text: 'rxm 42 · 55 instructions', title: 'rxm 42 · 55 instructions' },
      { text: `${text} · ${HINT}`, title: `${text} · ${WHOLE}` },
      { text: 'clif 42 · 55 instructions', title: 'clif 42 · 55 instructions' },
    ])
  })

  /** **A ROW NOT EVERY PROGRAM HAS MOVES NO OTHER**, so it is not beside the TM's, with the clif leg's under it. */
  it('is whole in the inspector, under every other row', () => {
    const without = programRows(curried({}, false))
    expect(without.at(-1)?.label, 'precondition: the TM’s rows are not the last').toMatch(/^clif /)
    expect(programRows(curried())).toEqual([...without, { label: 'TM functions', value: WHOLE }])
  })

  it('is there for a TM the result names after the legs of other kinds', () => {
    const legs = { [ASM_KEY]: RXM, [CLIF_KEY]: RXM, [TM_KEY]: CAPPED_TM, [LAMBDA_KEY]: LAMBDA }
    expect(hinted({ kind: 'result', gen: GEN, legs, pinned: false, curried: true, rxmCompiled: null } as never)).toBe(
      true,
    )
  })

  it('is not there for a program not lowered curried', () => {
    expect(hinted(curried({}, false))).toBe(false)
  })

  it('is not there for a TM that finished, faulted or was declined, at whatever cap another leg stopped', () => {
    const others = { [DEFAULT_RXM_KEY]: CAPPED_RXM, [CLIF_KEY]: CAPPED_RXM, [ASM_KEY]: CAPPED_RXM }
    const fault = { Fault: { message: 'a number the machine stores outgrew the 4-cell tape field' } }
    const declined = {
      ...TM.status,
      available: false,
      reason: 'no TM for this program',
      width: null,
      total_steps: null,
    }
    for (const [tm, why] of [
      [TM, 'finished'],
      [{ ...TM, value: fault }, 'faulted'],
      [{ status: declined, value: null }, 'declined'],
    ] as const)
      expect(hinted(curried({ ...others, [TM_KEY]: tm })), why).toBe(false)
  })
})

describe('programRows', () => {
  // §9: "Every row on its own line, the normal-form text included" — which is exactly what the strip
  // leaves out, and the one difference between the two readouts' content.
  it('keeps the normal-form text the strip drops, one row per fact', () => {
    const rows = programRows(result())
    expect(rows.map((r) => r.label)).toContain('λ normal form')
    expect(rows.every((r) => r.value !== '')).toBe(true)
    // THE STRIP'S OWN BUILDER IS THE CONTRAST, asserted rather than assumed: a claim that the inspector
    // keeps what the strip drops is only worth making beside the thing that drops it.
    expect(segmentsOf(result()).join(' ')).not.toContain('normal form')
  })

  /**
   * **A CUT NORMAL FORM CARRIES ITS MARK.** `results.ts` sets `note` on exactly one row, and the strip drops
   * that row, so the inspector is where it is printed. A DEPTH cut is not a prefix of the real term: closing
   * every open paren as the stack unwinds yields well-formed λ that reparses into a different, shorter term,
   * so an unmarked one reads as the answer.
   */
  it('carries the note on a cut normal form, the row the strip drops', () => {
    const deep = { ...LAMBDA, state: { ...LAMBDA.state, cut: 'Depth' as const } }
    const rows = programRows({
      kind: 'result',
      gen: GEN,
      legs: {
        [LAMBDA_KEY]: deep,
        [DEFAULT_RXM_KEY]: RXM,
        [TM_KEY]: TM,
        [CLIF_KEY]: CLIF_ABSENT,
        [ASM_KEY]: ASM_ABSENT,
      },
    } as never)
    const nf = rows.find((r) => r.label.includes('normal form') || r.label.includes('term so far'))
    expect(nf, 'no normal-form row to carry a note').toBeDefined()
    expect(nf?.note, 'the cut mark was dropped on the way to the inspector').toBeTruthy()
  })

  it('says a program that does not compile, with the error count', () => {
    expect(
      programRows({ kind: 'no-session', diagnostics: [] } as never)
        .map((r) => r.value)
        .join(' '),
    ).toContain('not compiled')
  })

  it('has no rows for a worker error, which the banner shows instead, nor for no result at all', () => {
    expect(programRows({ kind: 'error', error: new Error('x') } as never)).toEqual([])
    expect(programRows(null)).toEqual([])
  })
})
