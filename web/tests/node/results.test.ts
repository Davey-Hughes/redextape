import { describe, expect, it } from 'vitest'
import { DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import {
  DEFAULT_LLVM_KEY,
  DEFAULT_RXM_KEY,
  defaultAsmKey,
  defaultClifKey,
  defaultTmKey,
  LAMBDA_KEY,
  legOfKey,
} from '../../src/flag-keys'
import { LEG_NAME } from '../../src/legs'
import { type LambdaLeg, type ResultLegs, type RxmLeg, STEPPER_ABSENT, type TmLeg } from '../../src/protocol'
import type { ProgramResult } from '../../src/readout'
import { isCounted, legRows, noSessionRows, partOf, type Row, withoutPart } from '../../src/results'
import type { Diagnostic } from '../../src/types'
import { rxmSnapshot } from './rxm-fixtures'
import { lambdaFrame } from './session-fixtures'

const TM_KEY = defaultTmKey('unary', null)
const CLIF_KEY = defaultClifKey('as-built')
const ASM_KEY = defaultAsmKey(DEFAULT_ASM_CONFIG)
const makeLegs = (
  l: LambdaLeg,
  r: RxmLeg,
  t: TmLeg,
  c: RxmLeg = STEPPER_ABSENT,
  a: RxmLeg = STEPPER_ABSENT,
): ResultLegs => ({
  [LAMBDA_KEY]: l,
  [DEFAULT_RXM_KEY]: r,
  [TM_KEY]: t,
  [CLIF_KEY]: c,
  [ASM_KEY]: a,
})

type LegRow = Row & { readonly leg: string }
/** Every run's rows, each with the name of its leg, in the order `legs` names the runs. */
const resultRows = (legs: ResultLegs, rxmCompiled?: Readonly<Record<string, number | null>>): LegRow[] =>
  Object.keys(legs).flatMap((key) =>
    legRows(legs, key, rxmCompiled).map((row) => ({ leg: LEG_NAME[legOfKey(key)], ...row })),
  )

const okState = lambdaFrame('λf. λx. f (f x)', 7)

const lambdaOk: LambdaLeg = {
  status: { available: true, reason: '', node: null, run: 'Ended' },
  state: okState,
  value: { Value: { text: '42' } },
  declinedSpan: null,
}

const rxmOk = rxmSnapshot('Running')

const tmOk: TmLeg = {
  status: { available: true, reason: '', width: 8, run: 'Running', total_steps: 2870 },
  value: { Value: { text: '42' } },
}

const find = (rows: readonly LegRow[], leg: string, label: string) =>
  rows.find((r) => r.leg === leg && r.label === label)

describe('resultRows — the happy path', () => {
  const rows = resultRows(makeLegs(lambdaOk, rxmOk, tmOk))

  it('shows the λ normal form, step count and value', () => {
    expect(find(rows, 'λ', 'normal form')?.value).toBe('λf. λx. f (f x)')
    expect(find(rows, 'λ', 'steps')?.value).toBe('7 reductions')
    expect(find(rows, 'λ', 'value')?.value).toBe('42')
  })

  it('shows the TM fitted width, step count and value', () => {
    expect(find(rows, 'TM', 'width')?.value).toBe('8 cells')
    expect(find(rows, 'TM', 'steps')?.value).toBe('2,870 transitions')
    expect(find(rows, 'TM', 'value')?.value).toBe('42')
  })
})

describe('resultRows — a cut names its cause', () => {
  it('shows the text AND says it was cut, rather than choosing one', () => {
    const rows = resultRows(makeLegs({ ...lambdaOk, state: { ...okState, cut: 'Bytes' } }, rxmOk, tmOk))
    const row = find(rows, 'λ', 'normal form')
    expect(row?.value).toBe('λf. λx. f (f x)')
    expect(row?.note).toBe('… truncated at 64 KiB')
  })

  // The depth case is not a prefix of the real term — `parens` closes every open paren as the stack
  // unwinds, so the text can be well-formed λ that reparses into a DIFFERENT, shorter term. Saying
  // "truncated at 64 KiB" about a 6 KB term would be false twice over.
  it('names depth separately, because that text is not a prefix', () => {
    const rows = resultRows(makeLegs({ ...lambdaOk, state: { ...okState, cut: 'Depth' } }, rxmOk, tmOk))
    expect(find(rows, 'λ', 'normal form')?.note).toBe('… too deep to show in full')
  })

  it('says nothing when the walk ran to completion', () => {
    expect(find(resultRows(makeLegs(lambdaOk, rxmOk, tmOk)), 'λ', 'normal form')?.note).toBeUndefined()
  })
})

describe('resultRows — total_steps is read against tmValue, not against run', () => {
  // The pair `browser.rs` pins: a finished run reports run: "Running" because the CURSOR has not moved.
  it('calls it a length when a final configuration exists', () => {
    expect(find(resultRows(makeLegs(lambdaOk, rxmOk, tmOk)), 'TM', 'steps')?.value).toBe('2,870 transitions')
  })

  it('calls it a cap when tmValue is Unfinished, even though run is identical', () => {
    const capped: TmLeg = { status: { ...tmOk.status }, value: 'Unfinished' }
    expect(find(resultRows(makeLegs(lambdaOk, rxmOk, capped)), 'TM', 'steps')?.value).toBe(
      'stopped after 2,870 transitions at a cap',
    )
  })

  it('does not name which cap it hit', () => {
    const capped: TmLeg = { status: { ...tmOk.status }, value: 'Unfinished' }
    expect(find(resultRows(makeLegs(lambdaOk, rxmOk, capped)), 'TM', 'steps')?.value).not.toContain('step cap')
  })
})

describe('resultRows — refusals', () => {
  it('shows the λ reason instead of the leg when the backend declines', () => {
    const declined: LambdaLeg = {
      status: {
        available: false,
        reason: 'a closure assigns a variable captured from an outer scope',
        node: 12,
        run: null,
      },
      state: null,
      value: null,
      declinedSpan: { start: 44, end: 45 },
    }
    const rows = resultRows(makeLegs(declined, rxmOk, tmOk))
    expect(find(rows, 'λ', 'declined')?.value).toBe('a closure assigns a variable captured from an outer scope')
    expect(find(rows, 'λ', 'normal form')).toBeUndefined()
    // The TM leg still answers — a declined backend is not a failed compile.
    expect(find(rows, 'TM', 'value')?.value).toBe('42')
  })

  it('shows the rxm reason when that backend declines, and nothing else for it', () => {
    const declined: RxmLeg = {
      status: {
        available: false,
        reason: 'too deep',
        run: null,
        cap: null,
        total_steps: null,
      },
      value: null,
    }
    const rows = resultRows(makeLegs(lambdaOk, declined, tmOk)).filter((r) => r.leg === 'rxm')
    expect(rows).toEqual([{ leg: 'rxm', label: 'declined', value: 'too deep' }])
  })

  it('shows the TM reason and no width when that backend declines', () => {
    const declined: TmLeg = {
      status: {
        available: false,
        reason: 'the machine this program needs is too large to build',
        width: null,
        run: null,
        total_steps: null,
      },
      value: null,
    }
    const rows = resultRows(makeLegs(lambdaOk, rxmOk, declined))
    expect(find(rows, 'TM', 'declined')?.value).toBe('the machine this program needs is too large to build')
    expect(find(rows, 'TM', 'width')).toBeUndefined()
  })

  // Capped and DepthRefused are worded differently because raising the cap helps only one of them.
  it('distinguishes the step cap from a depth refusal', () => {
    const capped: LambdaLeg = { ...lambdaOk, status: { ...lambdaOk.status, run: 'Capped' }, value: 'Unfinished' }
    expect(find(resultRows(makeLegs(capped, rxmOk, tmOk)), 'λ', 'run')?.value).toBe('stopped at the step cap')

    const deep: LambdaLeg = { ...lambdaOk, status: { ...lambdaOk.status, run: 'DepthRefused' }, value: 'Unfinished' }
    expect(find(resultRows(makeLegs(deep, rxmOk, tmOk)), 'λ', 'run')?.value).toBe(
      'the term is deeper than the reducer allows',
    )
  })

  it('reports a fault as a fault rather than as an empty value', () => {
    const faulted: LambdaLeg = { ...lambdaOk, value: { Fault: { message: 'budget exhausted' } } }
    expect(find(resultRows(makeLegs(faulted, rxmOk, tmOk)), 'λ', 'value')?.value).toBe('fault: budget exhausted')
  })

  it('reports an undecodable normal form as an answer', () => {
    const undec: LambdaLeg = { ...lambdaOk, value: 'Undecodable' }
    expect(find(resultRows(makeLegs(undec, rxmOk, tmOk)), 'λ', 'value')?.value).toBe(
      'value or its type too large or too deep to decode',
    )
  })
})

// The worker posts `result` while a λ run may still be going, and `lambdaStatus().run` is `Running` then.
// `resultRows` must not call a term still `Running` a normal form, and must say the run goes on.
describe('resultRows — a λ run still going', () => {
  const running: LambdaLeg = { ...lambdaOk, status: { ...lambdaOk.status, run: 'Running' } }

  it('does not call the term a normal form', () => {
    expect(find(resultRows(makeLegs(running, rxmOk, tmOk)), 'λ', 'normal form')).toBeUndefined()
  })

  it('labels it "term so far" instead, still showing the text', () => {
    expect(find(resultRows(makeLegs(running, rxmOk, tmOk)), 'λ', 'term so far')?.value).toBe(okState.text)
  })

  it('says the term is still reducing', () => {
    const note = find(resultRows(makeLegs(running, rxmOk, tmOk)), 'λ', 'run')?.value
    expect(note).toBe('still reducing')
  })
})

describe('noSessionRows', () => {
  const err = (message: string): Diagnostic => ({ span: { start: 0, end: 1 }, severity: 'Error', message })
  const warn = (message: string): Diagnostic => ({ span: { start: 0, end: 1 }, severity: 'Warning', message })

  it('says the program did not compile and how many errors there were', () => {
    expect(noSessionRows([err('a'), err('b')])).toEqual([{ label: '', value: 'not compiled — 2 errors' }])
  })

  it('does not pluralize a single error', () => {
    expect(noSessionRows([err('a')])[0]?.value).toBe('not compiled — 1 error')
  })

  // `analyze` returns warnings too, and only an ERROR withholds the session. Counting the whole array
  // would report a number the user cannot reconcile with the markers in the gutter.
  it('counts only error-severity diagnostics', () => {
    expect(noSessionRows([err('a'), warn('b'), warn('c')])[0]?.value).toBe('not compiled — 1 error')
  })
})

describe('resultRows — a step count of one is singular, on every leg', () => {
  it('reads one reduction, one transition and one instruction', () => {
    const rows = resultRows(
      makeLegs(
        { ...lambdaOk, state: { ...okState, step: 1 } },
        { ...rxmOk, status: { ...rxmOk.status, total_steps: 1 } },
        { ...tmOk, status: { ...tmOk.status, total_steps: 1 } },
      ),
    )
    expect([
      find(rows, 'λ', 'steps')?.value,
      find(rows, 'rxm', 'steps')?.value,
      find(rows, 'TM', 'steps')?.value,
    ]).toEqual(['1 reduction', '1 instruction', '1 transition'])
  })

  it('and in a count that stopped, or goes on', () => {
    const rows = resultRows(
      makeLegs(
        lambdaOk,
        { status: { ...rxmOk.status, total_steps: 1 }, value: 'Unfinished' },
        { status: { ...tmOk.status, total_steps: 1 }, value: 'Unfinished' },
      ),
    )
    expect([find(rows, 'rxm', 'steps')?.value, find(rows, 'TM', 'steps')?.value]).toEqual([
      '1 instruction so far',
      'stopped after 1 transition at a cap',
    ])
  })
})

describe('resultRows — the rxm leg', () => {
  const rxm = (over: Partial<RxmLeg['status']>, value: RxmLeg['value']): RxmLeg => ({
    status: { ...rxmOk.status, ...over },
    value,
  })
  const steps = (a: RxmLeg) => find(resultRows(makeLegs(lambdaOk, a, tmOk)), 'rxm', 'steps')?.value

  it('counts a finished run in instructions and shows its value', () => {
    const rows = resultRows(makeLegs(lambdaOk, rxmOk, tmOk))
    expect(find(rows, 'rxm', 'steps')?.value).toBe('55 instructions')
    expect(find(rows, 'rxm', 'value')?.value).toBe('42')
  })

  /** **A RUN STILL GOING COUNTS WHAT IT HAS RUN SO FAR**; a cap is named once the run has reached it. */
  it('counts a run still going so far, and says a capped one stopped at a cap, naming a full one', () => {
    expect(steps(rxm({ total_steps: 5_000_000 }, 'Unfinished'))).toBe('5,000,000 instructions so far')
    expect(steps(rxm({ total_steps: 5_000_000, run: 'Capped', cap: 'Steps' }, 'Unfinished'))).toBe(
      'stopped after 5,000,000 instructions at a cap',
    )
    expect(steps(rxm({ total_steps: 1_100_009, run: 'Capped', cap: 'Stack' }, 'Unfinished'))).toBe(
      'stopped after 1,100,009 instructions — the call stack is full',
    )
  })

  /**
   * **A COUNT COMPILE'S CAP STOPPED IS NOT A COUNT SO FAR**: up to the total compile's run stopped at, the recording
   * has not reached that end, a step cap or a full one, and the row says a cap as the TM row does; past it, a raised
   * cap carried the recording on, and the count is the recording's so far.
   */
  it('says a run compile stopped at a cap stopped there while the recording is short of it, and counts past it so far', () => {
    const rows = (total: number, compiled: number) =>
      find(
        resultRows(makeLegs(lambdaOk, rxm({ total_steps: total }, 'Unfinished'), tmOk), {
          [DEFAULT_RXM_KEY]: compiled,
        }),
        'rxm',
        'steps',
      )?.value
    expect(rows(5_000_000, 5_000_000), 'at the step cap').toBe('stopped after 5,000,000 instructions at a cap')
    expect(rows(1_100_009, 1_100_009), 'at a stack cap').toBe('stopped after 1,100,009 instructions at a cap')
    expect(rows(5_100_000, 5_000_000), 'past a raised step cap').toBe('5,100,000 instructions so far')
    expect(
      legRows({ [CLIF_KEY]: rxm({ total_steps: 5_000_000 }, 'Unfinished') }, CLIF_KEY, { [CLIF_KEY]: 5_000_000 })[0]
        ?.value,
      'the CLIF count is the stepper’s so far',
    ).toBe('5,000,000 instructions so far')
  })

  it('counts a faulted run as an end, and its value says what faulted where', () => {
    const faulted = rxm({ run: 'Ended', total_steps: 12 }, { Fault: { message: 'head of empty list at pc5' } })
    expect(steps(faulted)).toBe('12 instructions')
    expect(find(resultRows(makeLegs(lambdaOk, faulted, tmOk)), 'rxm', 'value')?.value).toBe(
      'fault: head of empty list at pc5',
    )
  })
})

describe.each([CLIF_KEY, ASM_KEY, DEFAULT_LLVM_KEY])('the rows of a run with a stepper: %s', (key) => {
  it('are none while it has no stepper, not even a declined one', () => {
    expect(legRows({ [key]: STEPPER_ABSENT }, key)).toEqual([])
  })

  it('are those the rxm leg would give', () => {
    const part: RxmLeg = {
      status: { available: true, reason: '', run: 'Ended', cap: null, total_steps: 189 },
      value: { Value: { text: '24' } },
    }
    expect(legRows({ [key]: part }, key)).toEqual([
      { label: 'steps', value: '189 instructions' },
      { label: 'value', value: '24' },
    ])
    expect(legRows({ [key]: part }, key)).toEqual(legRows({ [DEFAULT_RXM_KEY]: part }, DEFAULT_RXM_KEY))
    const going: RxmLeg = { status: { ...part.status, run: 'Running', total_steps: 1_500 }, value: 'Unfinished' }
    expect(legRows({ [key]: going }, key)[0]?.value).toBe('1,500 instructions so far')
  })
})

describe('the rows of a result with several keys', () => {
  it('are those of the key asked for alone, and none for a key the result does not name', () => {
    const TM_BINARY = defaultTmKey('binary', null)
    const legs: ResultLegs = {
      [TM_BINARY]: { ...tmOk, status: { ...tmOk.status, width: 4 } },
      [TM_KEY]: tmOk,
    }
    const width = (key: string) => legRows(legs, key).find((r) => r.label === 'width')?.value
    expect([width(TM_KEY), width(TM_BINARY)]).toEqual(['8 cells', '4 cells'])
    expect(legRows(legs, 'tm:1f:unary:auto')).toEqual([])
  })

  it('counts each rxm run so far only past where its own compile stopped it', () => {
    const at84: RxmLeg = { status: { ...rxmOk.status, total_steps: 84 }, value: 'Unfinished' }
    const legs: ResultLegs = { [DEFAULT_RXM_KEY]: at84, 'rxm:3ff': at84 }
    const steps = resultRows(legs, { [DEFAULT_RXM_KEY]: 84, 'rxm:3ff': 57 }).filter((r) => r.label === 'steps')
    expect(steps.map((r) => r.value)).toEqual(['stopped after 84 instructions at a cap', '84 instructions so far'])
  })
})

describe('a run’s part of a stored result', () => {
  const CLIF_OPT = defaultClifKey('optimized')
  const clif = rxmSnapshot('Running')
  const stored = (legs: ResultLegs): ProgramResult => ({
    kind: 'result',
    gen: 1,
    legs,
    curried: false,
    rxmCompiled: {},
  })
  const r = stored(makeLegs(lambdaOk, rxmOk, tmOk, clif))

  /** A view shows its old run until the one chosen is ready, so for a while a result names one of the two or both. */
  it('is that of the exact key alone', () => {
    expect(partOf(r, CLIF_KEY)).toBe(clif)
    expect(partOf(r, CLIF_OPT), 'another run of its kind').toBeUndefined()
    expect(partOf(r, 'rxm:1f')).toBeUndefined()
    expect(partOf(null, CLIF_KEY)).toBeUndefined()
    expect(partOf({ kind: 'no-session', diagnostics: [] }, CLIF_KEY)).toBeUndefined()
  })

  it('counts a run with a stepper once it is available, and an rxm or TM run that was declined too', () => {
    expect([LAMBDA_KEY, DEFAULT_RXM_KEY, TM_KEY, CLIF_KEY].every((key) => isCounted(r, key))).toBe(true)
    expect(isCounted(r, ASM_KEY), 'absent').toBe(false)
    expect(isCounted(stored({ [DEFAULT_LLVM_KEY]: STEPPER_ABSENT }), DEFAULT_LLVM_KEY), 'an absent llvm').toBe(false)
    expect(isCounted(stored({ [DEFAULT_LLVM_KEY]: clif }), DEFAULT_LLVM_KEY)).toBe(true)
    expect(isCounted(r, CLIF_OPT), 'not named').toBe(false)
    const declined: RxmLeg = { ...STEPPER_ABSENT, status: { ...STEPPER_ABSENT.status, reason: 'too many registers' } }
    expect(isCounted(stored({ [DEFAULT_RXM_KEY]: declined }), DEFAULT_RXM_KEY)).toBe(true)
  })

  it('is taken out by its key, and no other with it', () => {
    const both = stored({ [CLIF_KEY]: clif, [CLIF_OPT]: clif, [TM_KEY]: tmOk })
    expect(withoutPart(both, CLIF_KEY)).toEqual(stored({ [CLIF_OPT]: clif, [TM_KEY]: tmOk }))
    expect(withoutPart(both, TM_KEY)).toEqual(stored({ [CLIF_KEY]: clif, [CLIF_OPT]: clif }))
    expect(partOf(both, CLIF_KEY), 'the result it was given stands').toBe(clif)
    expect(withoutPart(both, ASM_KEY), 'with nothing to take out').toBe(both)
  })
})
