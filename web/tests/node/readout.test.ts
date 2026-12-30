import { describe, expect, it } from 'vitest'
import { DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import { DEFAULT_RXM_KEY, defaultAsmKey, defaultClifKey, defaultTmKey, LAMBDA_KEY } from '../../src/flag-keys'
import { STEPPER_ABSENT } from '../../src/protocol'
import {
  type ProgramResult,
  programRows,
  programSegments,
  type ResultEntry,
  withKeptParts,
  withoutGone,
} from '../../src/readout'
import type { ViewLegs } from '../../src/view-legs'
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
const result = (gen = GEN) =>
  ({
    kind: 'result',
    gen,
    legs: {
      [LAMBDA_KEY]: LAMBDA,
      [DEFAULT_RXM_KEY]: RXM,
      [TM_KEY]: TM,
      [CLIF_KEY]: STEPPER_ABSENT,
      [ASM_KEY]: STEPPER_ABSENT,
    },
  }) as never
/** An entry for each run `r` names, in its order, as the page's views of one run of each kind give them. */
const everyRun = (r: ProgramResult | null): ResultEntry[] =>
  r?.kind === 'result'
    ? Object.keys(r.legs).flatMap((key) => (key === LAMBDA_KEY ? [] : [{ key, flags: `flags of ${key}` }]))
    : []
const segmentsOf = (r: ProgramResult | null) => programSegments(r, everyRun(r)).map((s) => s.text)
const rowsOf = (r: ProgramResult | null) => programRows(r, everyRun(r))
/** The strip for `result()`. */
const PLAIN = ['λ 42 · 7 reductions', 'rxm 42 · 55 instructions', 'TM 42 · 2,870 transitions · width 8']

describe('programSegments', () => {
  it('reads value and counts per leg, with no normal-form text', () => {
    expect(segmentsOf(result())).toEqual(PLAIN)
  })

  it('says a program that does not compile, and how many errors', () => {
    const s = segmentsOf({
      kind: 'no-session',
      diagnostics: [{ severity: 'Error' }, { severity: 'Warning' }],
    } as never)
    expect(s).toEqual(['not compiled — 1 error'])
  })

  /**
   * **CLIF HAS A SEGMENT ONLY WHILE ITS LEG HAS ROWS**: none while no stepper is built (`PLAIN`, beside `STEPPER_ABSENT`),
   * and the rxm leg's words under CLIF's name once one runs.
   */
  it('gives the CLIF and asm legs a segment only while each has rows, in the rxm leg’s words', () => {
    const r = {
      kind: 'result',
      gen: GEN,
      legs: { [LAMBDA_KEY]: LAMBDA, [DEFAULT_RXM_KEY]: RXM, [TM_KEY]: TM, [CLIF_KEY]: RXM, [ASM_KEY]: RXM },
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
        [CLIF_KEY]: STEPPER_ABSENT,
        [ASM_KEY]: STEPPER_ABSENT,
      },
    } as never
    expect(segmentsOf(r)[2]).toBe('TM declined — no TM for this program')
    expect(rowsOf(r).filter((row) => row.label.startsWith('TM'))).toEqual([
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
    const rows = rowsOf({ kind: 'result', gen: GEN, legs } as never)
    expect(rows.filter((r) => r.label.endsWith('recording'))).toEqual([])
    const read = [...rows.map((r) => r.value), ...segmentsOf({ kind: 'result', gen: GEN, legs } as never)]
    expect(read.filter((text) => REMOVED_STEP_WORDS.some((w) => text.includes(w)))).toEqual([])
  })
})

/**
 * **EACH RUN HAS AN ENTRY OF ITS OWN**, in the order it is given, named by its flags too where another run of its kind
 * has one: the same words twice would not say which is which.
 */
describe('the runs of one kind', () => {
  const counted = (part: object, total_steps: number, text: string) => ({
    ...part,
    status: { ...(part as typeof RXM).status, total_steps },
    value: { Value: { text } },
  })
  const RXM_2 = 'rxm:7ff'
  const RUNS = { [RXM_2]: counted(RXM, 57, '15'), [DEFAULT_RXM_KEY]: counted(RXM, 84, '15') }
  const BOTH: readonly ResultEntry[] = [
    { key: DEFAULT_RXM_KEY, flags: '' },
    { key: RXM_2, flags: '-O2' },
  ]
  const resultOf = (legs: object) => ({ kind: 'result', gen: GEN, legs, curried: false, rxmCompiled: {} }) as never
  const strip = (legs: object, entries: readonly ResultEntry[]) =>
    programSegments(resultOf(legs), entries).map((s) => s.text)
  const labels = (legs: object, entries: readonly ResultEntry[]) =>
    programRows(resultOf(legs), entries).map((r) => r.label)

  it('names each run by its flags where a kind has several', () => {
    expect(strip(RUNS, BOTH)).toEqual(['rxm (-O0) 15 · 84 instructions', 'rxm (-O2) 15 · 57 instructions'])
    expect(labels(RUNS, BOTH)).toEqual(['rxm (-O0) steps', 'rxm (-O0) value', 'rxm (-O2) steps', 'rxm (-O2) value'])
  })

  it('names a lone run by its kind', () => {
    expect(strip(RUNS, BOTH.slice(0, 1)), 'the only one with an entry').toEqual(['rxm 15 · 84 instructions'])
    expect(strip(RUNS, BOTH.slice(1)), 'whatever its flags').toEqual(['rxm 15 · 57 instructions'])
    expect(labels(RUNS, BOTH.slice(1))).toEqual(['rxm steps', 'rxm value'])
    const clif = [
      { key: CLIF_KEY, flags: '' },
      { key: 'clif:7ff:speed', flags: '-O2' },
    ]
    const uncounted = { [CLIF_KEY]: counted(RXM, 185, '15'), 'clif:7ff:speed': STEPPER_ABSENT }
    expect(strip(uncounted, clif), 'the other not counted yet').toEqual(['clif 15 · 185 instructions'])
  })

  /** With no TM view open, nothing else on the page says that a width was chosen rather than fitted. */
  it('marks the pinned TM run alone', () => {
    const at = (width: number | null) => ({ ...TM, status: { ...TM.status, width } })
    const legs = { 'tm:0:unary:8': at(8), 'tm:0:binary:auto': at(4), 'tm:0:symbolic:3': at(null) }
    const entries = [
      { key: 'tm:0:unary:8', flags: '--field-width 8' },
      { key: 'tm:0:binary:auto', flags: '--encoding binary' },
      { key: 'tm:0:symbolic:3', flags: '--encoding symbolic' },
    ]
    expect(strip(legs, entries)).toEqual([
      'TM (--field-width 8) 42 · 2,870 transitions · width 8 (pinned)',
      'TM (--encoding binary) 42 · 2,870 transitions · width 4',
      'TM (--encoding symbolic) 42 · 2,870 transitions',
    ])
    const widths = programRows(resultOf(legs), entries).filter((r) => r.label.endsWith('width'))
    expect(widths.map((r) => r.value)).toEqual(['8 cells (pinned)', '4 cells'])
    expect(strip(legs, entries.slice(0, 1))).toEqual(['TM 42 · 2,870 transitions · width 8 (pinned)'])
  })

  it('says one run declined and still shows the other', () => {
    const declined = { status: { ...RXM.status, available: false, reason: 'too many registers' }, value: null }
    expect(strip({ ...RUNS, [RXM_2]: declined }, BOTH)).toEqual([
      'rxm (-O0) 15 · 84 instructions',
      'rxm (-O2) declined — too many registers',
    ])
  })

  it('tells a curried TM stopped at a cap what to do, and not one beside it that finished', () => {
    const capped = { ...TM, value: 'Unfinished' }
    const legs = { [TM_KEY]: capped, 'tm:0:binary:auto': TM }
    const entries = [
      { key: TM_KEY, flags: '' },
      { key: 'tm:0:binary:auto', flags: '--encoding binary' },
    ]
    const r = { ...(resultOf(legs) as object), curried: true } as never
    expect(programSegments(r, entries).map((s) => s.text.includes('curried'))).toEqual([true, false])
    expect(programRows(r, entries).filter((row) => row.value.includes('curried'))).toHaveLength(1)
  })
})

/** **THE WORKER COUNTS NO RUN IN ITS FIRST FILL**, so a `result` can come without a run that has an entry. */
describe('withKeptParts', () => {
  const NEXT_KEY = defaultClifKey('optimized')
  const counted = (steps: number) => ({ ...RXM, status: { ...RXM.status, total_steps: steps } })
  type Stored = Extract<ProgramResult, { kind: 'result' }>
  const stored = (legs: object, gen = GEN, rxmCompiled: Stored['rxmCompiled'] = {}): Stored =>
    ({ kind: 'result', gen, legs, curried: false, rxmCompiled }) as never
  const LAST = stored({ [CLIF_KEY]: counted(185) })
  const UNCOUNTED = stored({ [NEXT_KEY]: STEPPER_ABSENT })
  /** A results line that has the entries of `keys` a result counts. */
  const showing =
    (...keys: string[]): ViewLegs['entries'] =>
    (has) =>
      keys.filter(has).map((key) => ({ key, flags: '' }))

  it('is the next result, with the part of each run that keeps its entry and that it does not count', () => {
    expect(withKeptParts(LAST, UNCOUNTED, showing(CLIF_KEY)).legs).toEqual({
      [NEXT_KEY]: STEPPER_ABSENT,
      [CLIF_KEY]: counted(185),
    })
    const tm = { ...TM, value: 'Unfinished' }
    const machines = stored({ [DEFAULT_RXM_KEY]: RXM, [TM_KEY]: tm })
    expect(withKeptParts(machines, stored({}), showing(DEFAULT_RXM_KEY, TM_KEY)).legs, 'of any kind').toEqual({
      [DEFAULT_RXM_KEY]: RXM,
      [TM_KEY]: tm,
    })
  })

  it('has its own part of a run it counts, and none of a run with no entry', () => {
    const next = stored({ [CLIF_KEY]: counted(127) })
    expect(withKeptParts(LAST, next, showing(CLIF_KEY)).legs).toEqual({ [CLIF_KEY]: counted(127) })
    expect(withKeptParts(LAST, UNCOUNTED, showing()).legs).toEqual({ [NEXT_KEY]: STEPPER_ABSENT })
  })

  it('takes nothing of another program, nor where there was none', () => {
    const all = showing(CLIF_KEY)
    for (const last of [stored(LAST.legs, GEN - 1), null, { kind: 'error', error: new Error('thrown') } as const])
      expect(withKeptParts(last, UNCOUNTED, all).legs).toEqual({ [NEXT_KEY]: STEPPER_ABSENT })
  })

  /** Read without where its compile stopped, a run at a cap would say that it goes on. */
  it('says of an rxm run kept what it said before', () => {
    const at84 = { status: { ...RXM.status, run: 'Running', total_steps: 84 }, value: 'Unfinished' }
    const last = stored({ [DEFAULT_RXM_KEY]: at84 }, GEN, { [DEFAULT_RXM_KEY]: 84 })
    const entries = [{ key: DEFAULT_RXM_KEY, flags: '' }]
    const kept = withKeptParts(last, stored({}), () => entries)
    expect(programSegments(kept, entries)).toEqual(programSegments(last, entries))
    expect(programSegments(last, entries)[0]?.text).toContain('stopped after 84 instructions at a cap')
  })
})

/** The part of a run being left goes on being counted, which is no news of the run chosen. */
describe('a run being left', () => {
  const at = (steps: number) => ({ ...RXM, status: { ...RXM.status, total_steps: steps } })
  type Stored = Extract<ProgramResult, { kind: 'result' }>
  const stored = (steps: number): Stored =>
    ({ kind: 'result', gen: GEN, legs: { [CLIF_KEY]: at(steps) }, curried: false, rxmCompiled: {} }) as never
  const LEAVING: readonly ResultEntry[] = [{ key: CLIF_KEY, flags: '', left: true }]
  const STAYING: readonly ResultEntry[] = [{ key: CLIF_KEY, flags: '' }]

  it('is said to be where it was at the choice, over the results after, in the strip and the inspector', () => {
    const left = withoutGone(stored(101), new Set([CLIF_KEY]), LEAVING) as Stored
    const next = withKeptParts(left, stored(185), () => LEAVING)
    const later = withoutGone(next, new Set([CLIF_KEY]), LEAVING) as Stored
    expect(programSegments(later, LEAVING)).toEqual(programSegments(stored(101), LEAVING))
    expect(programRows(later, LEAVING)).toEqual(programRows(stored(101), LEAVING))
    expect(later.legs, 'its own count, for the views on it').toEqual(stored(185).legs)
    const back = withoutGone(later, new Set([CLIF_KEY]), STAYING)
    expect(back, 'as if never left').toEqual(stored(185))
  })

  it('has that for its part once let go of, until its entry goes', () => {
    const left = withoutGone(stored(101), new Set([CLIF_KEY]), LEAVING) as Stored
    const next = withKeptParts(left, stored(185), () => LEAVING)
    const gone = withoutGone(next, new Set(), LEAVING)
    expect(withoutGone(gone, new Set([CLIF_KEY]), STAYING), 'chosen again').toEqual(stored(101))
    expect(withoutGone(gone, new Set(), []), 'with no entry').toEqual({ ...stored(101), legs: {} })
  })

  it('is said to be nowhere where it had no part at the choice', () => {
    const none = { ...stored(101), legs: {} }
    expect(withoutGone(none, new Set([CLIF_KEY]), LEAVING)).toEqual(none)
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
        [ASM_KEY]: STEPPER_ABSENT,
        ...legs,
      },
      curried: flag,
      rxmCompiled: {},
    }) as never
  /** Whether each readout has the hint, which is in both or in neither. */
  const hinted = (r: never): boolean => {
    const segments = programSegments(r, everyRun(r))
    const strip = segments.some((s) => s.text.includes('curried'))
    expect(segments.some((s) => s.title.includes('curried'))).toBe(strip)
    expect(rowsOf(r).some((row) => row.value.includes('curried'))).toBe(strip)
    return strip
  }

  it('ends the TM’s segment, and is whole in its tooltip', () => {
    const text = 'TM not finished · stopped after 5,000,000 transitions at a cap · width 8'
    expect(programSegments(curried(), everyRun(curried()))).toEqual([
      { text: 'λ 42 · 7 reductions', title: 'λ 42 · 7 reductions' },
      { text: 'rxm 42 · 55 instructions', title: 'rxm 42 · 55 instructions' },
      { text: `${text} · ${HINT}`, title: `${text} · ${WHOLE}` },
      { text: 'clif 42 · 55 instructions', title: 'clif 42 · 55 instructions' },
    ])
  })

  /** **A ROW NOT EVERY PROGRAM HAS MOVES NO OTHER**, so it is not beside the TM's, with the clif leg's under it. */
  it('is whole in the inspector, under every other row', () => {
    const without = rowsOf(curried({}, false))
    expect(without.at(-1)?.label, 'precondition: the TM’s rows are not the last').toMatch(/^clif /)
    expect(rowsOf(curried())).toEqual([...without, { label: 'TM functions', value: WHOLE }])
  })

  it('is there for a TM the result names after the legs of other kinds', () => {
    const legs = { [ASM_KEY]: RXM, [CLIF_KEY]: RXM, [TM_KEY]: CAPPED_TM, [LAMBDA_KEY]: LAMBDA }
    expect(hinted({ kind: 'result', gen: GEN, legs, curried: true, rxmCompiled: {} } as never)).toBe(true)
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
    const rows = rowsOf(result())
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
    const rows = rowsOf({
      kind: 'result',
      gen: GEN,
      legs: {
        [LAMBDA_KEY]: deep,
        [DEFAULT_RXM_KEY]: RXM,
        [TM_KEY]: TM,
        [CLIF_KEY]: STEPPER_ABSENT,
        [ASM_KEY]: STEPPER_ABSENT,
      },
    } as never)
    const nf = rows.find((r) => r.label.includes('normal form') || r.label.includes('term so far'))
    expect(nf, 'no normal-form row to carry a note').toBeDefined()
    expect(nf?.note, 'the cut mark was dropped on the way to the inspector').toBeTruthy()
  })

  it('says a program that does not compile, with the error count', () => {
    expect(
      rowsOf({ kind: 'no-session', diagnostics: [] } as never)
        .map((r) => r.value)
        .join(' '),
    ).toContain('not compiled')
  })

  it('has no rows for a worker error, which the banner shows instead, nor for no result at all', () => {
    expect(rowsOf({ kind: 'error', error: new Error('x') } as never)).toEqual([])
    expect(rowsOf(null)).toEqual([])
  })
})
