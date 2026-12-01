import { describe, expect, it } from 'vitest'
import { ASM_ABSENT, CLIF_ABSENT } from '../../src/protocol'
import { programRows, programSegments } from '../../src/readout'
import { REMOVED_STEP_WORDS } from '../removed-wording'
import { rxmSnapshot } from './rxm-fixtures'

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
    legs: { lambda: LAMBDA, rxm: RXM, tm: TM, clif: CLIF_ABSENT, asm: ASM_ABSENT },
    pinned,
  }) as never
/** The strip for `result()`. */
const PLAIN = ['λ 42 · 7 reductions', 'rxm 42 · 55 instructions', 'TM 42 · 2,870 transitions · width 8']

describe('programSegments', () => {
  it('reads value and counts per leg, with no normal-form text', () => {
    expect(programSegments(result())).toEqual(PLAIN)
  })

  /**
   * **A PINNED WIDTH IS MARKED, IN THE STRIP AND IN THE INSPECTOR** (the TM width design, decision 23): with no TM
   * view open, nothing else on the page says the width was chosen rather than fitted.
   */
  it('marks a pinned TM width, and not auto’s', () => {
    const widthRow = (r: never) => programRows(r).find((row) => row.label === 'TM width')
    expect(programSegments(result(GEN, true))[2]).toBe('TM 42 · 2,870 transitions · width 8 (pinned)')
    expect(widthRow(result(GEN, true))?.value).toBe('8 cells (pinned)')
    expect(programSegments(result(GEN, false))[2]).toBe('TM 42 · 2,870 transitions · width 8')
    expect(widthRow(result(GEN, false))?.value).toBe('8 cells')
  })

  it('says a program that does not compile, and how many errors', () => {
    const s = programSegments({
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
      legs: { lambda: LAMBDA, rxm: RXM, tm: TM, clif: RXM, asm: RXM },
      pinned: false,
    }
    expect(programSegments(r as never)).toEqual([...PLAIN, 'clif 42 · 55 instructions', 'asm 42 · 55 instructions'])
  })

  it('says nothing for a leg that was declined but its reason', () => {
    const declined = { status: { ...TM.status, available: false, reason: 'no TM for this program' }, value: null }
    const r = {
      kind: 'result',
      gen: GEN,
      legs: { lambda: LAMBDA, rxm: RXM, tm: declined, clif: CLIF_ABSENT, asm: ASM_ABSENT },
    } as never
    expect(programSegments(r)[2]).toBe('TM declined — no TM for this program')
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
      lambda: { ...LAMBDA, status: { ...LAMBDA.status, run: 'Running' as const }, value: 'Unfinished' },
      rxm: { status: { ...going.status, total_steps: 40_000 }, value: 'Unfinished' },
      tm: { ...TM, value: 'Unfinished' },
      clif: { status: { ...going.status, run: 'Capped', cap: 'Steps', total_steps: 5_000_000 }, value: 'Unfinished' },
      asm: { status: { ...going.status, run: 'Capped', cap: 'Steps', total_steps: 5_000_000 }, value: 'Unfinished' },
    }
    const rows = programRows({ kind: 'result', gen: GEN, legs, pinned: false } as never)
    expect(rows.filter((r) => r.label.endsWith('recording'))).toEqual([])
    const read = [...rows.map((r) => r.value), ...programSegments({ kind: 'result', gen: GEN, legs } as never)]
    expect(read.filter((text) => REMOVED_STEP_WORDS.some((w) => text.includes(w)))).toEqual([])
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
    expect(programSegments(result()).join(' ')).not.toContain('normal form')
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
      legs: { lambda: deep, rxm: RXM, tm: TM, clif: CLIF_ABSENT, asm: ASM_ABSENT },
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
