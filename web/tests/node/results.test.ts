import { describe, expect, it } from 'vitest'
import { ASM_ABSENT, CLIF_ABSENT, type LambdaLeg, type RxmLeg, type TmLeg } from '../../src/protocol'
import { asmResultRows, clifResultRows, noSessionRows, resultRows } from '../../src/results'
import type { Diagnostic } from '../../src/types'
import { rxmSnapshot } from './rxm-fixtures'
import { lambdaFrame } from './session-fixtures'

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

const find = (rows: ReturnType<typeof resultRows>, leg: string, label: string) =>
  rows.find((r) => r.leg === leg && r.label === label)

describe('resultRows — the happy path', () => {
  const rows = resultRows({ lambda: lambdaOk, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT })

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
    const rows = resultRows({
      lambda: { ...lambdaOk, state: { ...okState, cut: 'Bytes' } },
      rxm: rxmOk,
      tm: tmOk,
      clif: CLIF_ABSENT,
      asm: ASM_ABSENT,
    })
    const row = find(rows, 'λ', 'normal form')
    expect(row?.value).toBe('λf. λx. f (f x)')
    expect(row?.note).toBe('… truncated at 64 KiB')
  })

  // The depth case is not a prefix of the real term — `parens` closes every open paren as the stack
  // unwinds, so the text can be well-formed λ that reparses into a DIFFERENT, shorter term. Saying
  // "truncated at 64 KiB" about a 6 KB term would be false twice over.
  it('names depth separately, because that text is not a prefix', () => {
    const rows = resultRows({
      lambda: { ...lambdaOk, state: { ...okState, cut: 'Depth' } },
      rxm: rxmOk,
      tm: tmOk,
      clif: CLIF_ABSENT,
      asm: ASM_ABSENT,
    })
    expect(find(rows, 'λ', 'normal form')?.note).toBe('… too deep to show in full')
  })

  it('says nothing when the walk ran to completion', () => {
    expect(
      find(
        resultRows({ lambda: lambdaOk, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }),
        'λ',
        'normal form',
      )?.note,
    ).toBeUndefined()
  })
})

describe('resultRows — total_steps is read against tmValue, not against run', () => {
  // The pair `browser.rs` pins: a finished run reports run: "Running" because the CURSOR has not moved.
  it('calls it a length when a final configuration exists', () => {
    expect(
      find(resultRows({ lambda: lambdaOk, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }), 'TM', 'steps')
        ?.value,
    ).toBe('2,870 transitions')
  })

  it('calls it a cap when tmValue is Unfinished, even though run is identical', () => {
    const capped: TmLeg = { status: { ...tmOk.status }, value: 'Unfinished' }
    expect(
      find(resultRows({ lambda: lambdaOk, rxm: rxmOk, tm: capped, clif: CLIF_ABSENT, asm: ASM_ABSENT }), 'TM', 'steps')
        ?.value,
    ).toBe('stopped after 2,870 transitions at a cap')
  })

  it('does not name which cap it hit', () => {
    const capped: TmLeg = { status: { ...tmOk.status }, value: 'Unfinished' }
    expect(
      find(resultRows({ lambda: lambdaOk, rxm: rxmOk, tm: capped, clif: CLIF_ABSENT, asm: ASM_ABSENT }), 'TM', 'steps')
        ?.value,
    ).not.toContain('step cap')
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
    const rows = resultRows({ lambda: declined, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT })
    expect(find(rows, 'λ', 'declined')?.value).toBe('a closure assigns a variable captured from an outer scope')
    expect(find(rows, 'λ', 'normal form')).toBeUndefined()
    // The TM leg still answers — a declined backend is not a failed compile.
    expect(find(rows, 'TM', 'value')?.value).toBe('42')
  })

  it('shows the rxm reason when that backend declines, and nothing else for it', () => {
    const declined: RxmLeg = {
      status: {
        available: false,
        reason: 'the program nests deeper than the rxm lowering allows',
        run: null,
        cap: null,
        total_steps: null,
      },
      value: null,
    }
    const rows = resultRows({ lambda: lambdaOk, rxm: declined, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }).filter(
      (r) => r.leg === 'rxm',
    )
    expect(rows).toEqual([
      { leg: 'rxm', label: 'declined', value: 'the program nests deeper than the rxm lowering allows' },
    ])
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
    const rows = resultRows({ lambda: lambdaOk, rxm: rxmOk, tm: declined, clif: CLIF_ABSENT, asm: ASM_ABSENT })
    expect(find(rows, 'TM', 'declined')?.value).toBe('the machine this program needs is too large to build')
    expect(find(rows, 'TM', 'width')).toBeUndefined()
  })

  // Capped and DepthRefused are worded differently because raising the cap helps only one of them.
  it('distinguishes the step cap from a depth refusal', () => {
    const capped: LambdaLeg = { ...lambdaOk, status: { ...lambdaOk.status, run: 'Capped' }, value: 'Unfinished' }
    expect(
      find(resultRows({ lambda: capped, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }), 'λ', 'run')?.value,
    ).toBe('stopped at the step cap')

    const deep: LambdaLeg = { ...lambdaOk, status: { ...lambdaOk.status, run: 'DepthRefused' }, value: 'Unfinished' }
    expect(
      find(resultRows({ lambda: deep, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }), 'λ', 'run')?.value,
    ).toBe('the term is deeper than the reducer allows')
  })

  it('reports a fault as a fault rather than as an empty value', () => {
    const faulted: LambdaLeg = { ...lambdaOk, value: { Fault: { message: 'budget exhausted' } } }
    expect(
      find(resultRows({ lambda: faulted, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }), 'λ', 'value')
        ?.value,
    ).toBe('fault: budget exhausted')
  })

  it('reports an undecodable normal form as an answer', () => {
    const undec: LambdaLeg = { ...lambdaOk, value: 'Undecodable' }
    expect(
      find(resultRows({ lambda: undec, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }), 'λ', 'value')
        ?.value,
    ).toBe('no encoding for this type')
  })
})

// The worker posts `result` while a λ run may still be going, and `lambdaStatus().run` is `Running` then.
// `resultRows` must not call a term still `Running` a normal form, and must say the run goes on.
describe('resultRows — a λ run still going', () => {
  const running: LambdaLeg = { ...lambdaOk, status: { ...lambdaOk.status, run: 'Running' } }

  it('does not call the term a normal form', () => {
    expect(
      find(
        resultRows({ lambda: running, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }),
        'λ',
        'normal form',
      ),
    ).toBeUndefined()
  })

  it('labels it "term so far" instead, still showing the text', () => {
    expect(
      find(
        resultRows({ lambda: running, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }),
        'λ',
        'term so far',
      )?.value,
    ).toBe(okState.text)
  })

  it('says the term is still reducing', () => {
    const note = find(
      resultRows({ lambda: running, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }),
      'λ',
      'run',
    )?.value
    expect(note).toBe('still reducing')
  })
})

describe('noSessionRows', () => {
  const err = (message: string): Diagnostic => ({ span: { start: 0, end: 1 }, severity: 'Error', message })
  const warn = (message: string): Diagnostic => ({ span: { start: 0, end: 1 }, severity: 'Warning', message })

  it('says the program did not compile and how many errors there were', () => {
    expect(noSessionRows([err('a'), err('b')])).toEqual([{ leg: '', label: '', value: 'not compiled — 2 errors' }])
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
    const rows = resultRows({
      lambda: { ...lambdaOk, state: { ...okState, step: 1 } },
      rxm: { ...rxmOk, status: { ...rxmOk.status, total_steps: 1 } },
      tm: { ...tmOk, status: { ...tmOk.status, total_steps: 1 } },
      clif: CLIF_ABSENT,
      asm: ASM_ABSENT,
    })
    expect([
      find(rows, 'λ', 'steps')?.value,
      find(rows, 'rxm', 'steps')?.value,
      find(rows, 'TM', 'steps')?.value,
    ]).toEqual(['1 reduction', '1 instruction', '1 transition'])
  })

  it('and in a count that stopped, or goes on', () => {
    const rows = resultRows({
      lambda: lambdaOk,
      rxm: { status: { ...rxmOk.status, total_steps: 1 }, value: 'Unfinished' },
      tm: { status: { ...tmOk.status, total_steps: 1 }, value: 'Unfinished' },
      clif: CLIF_ABSENT,
      asm: ASM_ABSENT,
    })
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
  const steps = (a: RxmLeg) =>
    find(resultRows({ lambda: lambdaOk, rxm: a, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }), 'rxm', 'steps')?.value

  it('counts a finished run in instructions and shows its value', () => {
    const rows = resultRows({ lambda: lambdaOk, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT })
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
        resultRows(
          {
            lambda: lambdaOk,
            rxm: rxm({ total_steps: total }, 'Unfinished'),
            tm: tmOk,
            clif: CLIF_ABSENT,
            asm: ASM_ABSENT,
          },
          compiled,
        ),
        'rxm',
        'steps',
      )?.value
    expect(rows(5_000_000, 5_000_000), 'at the step cap').toBe('stopped after 5,000,000 instructions at a cap')
    expect(rows(1_100_009, 1_100_009), 'at a stack cap').toBe('stopped after 1,100,009 instructions at a cap')
    expect(rows(5_100_000, 5_000_000), 'past a raised step cap').toBe('5,100,000 instructions so far')
    expect(
      clifResultRows(rxm({ total_steps: 5_000_000 }, 'Unfinished'))[0]?.value,
      'the CLIF count is the stepper’s so far',
    ).toBe('5,000,000 instructions so far')
  })

  it('counts a faulted run as an end, and its value says what faulted where', () => {
    const faulted = rxm({ run: 'Ended', total_steps: 12 }, { Fault: { message: 'head of empty list at pc5' } })
    expect(steps(faulted)).toBe('12 instructions')
    expect(
      find(resultRows({ lambda: lambdaOk, rxm: faulted, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }), 'rxm', 'value')
        ?.value,
    ).toBe('fault: head of empty list at pc5')
  })

  it('lists the legs in order, λ then rxm then TM', () => {
    const legs = resultRows({ lambda: lambdaOk, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }).map(
      (r) => r.leg,
    )
    expect([...new Set(legs)]).toEqual(['λ', 'rxm', 'TM'])
  })
})

describe('clifResultRows', () => {
  it('has no rows while no CLIF stepper is built, not even a declined one', () => {
    expect(clifResultRows(CLIF_ABSENT)).toEqual([])
  })

  it('gives the rows the rxm leg would give, under the CLIF leg’s name', () => {
    const part: RxmLeg = {
      status: { available: true, reason: '', run: 'Ended', cap: null, total_steps: 189 },
      value: { Value: { text: '24' } },
    }
    const asRxm = resultRows({ lambda: lambdaOk, rxm: part, tm: tmOk, clif: CLIF_ABSENT, asm: ASM_ABSENT }).filter(
      (r) => r.leg === 'rxm',
    )
    expect(clifResultRows(part)).toEqual(asRxm.map((r) => ({ ...r, leg: 'clif' })))
    expect(clifResultRows(part)).toEqual([
      { leg: 'clif', label: 'steps', value: '189 instructions' },
      { leg: 'clif', label: 'value', value: '24' },
    ])
    const going: RxmLeg = { status: { ...part.status, run: 'Running', total_steps: 1_500 }, value: 'Unfinished' }
    expect(clifResultRows(going)[0]?.value).toBe('1,500 instructions so far')
  })
})

describe('asmResultRows', () => {
  it('has no rows when asm is absent', () => {
    expect(asmResultRows(ASM_ABSENT)).toEqual([])
  })

  it('gives the rows under asm’s name and includes asm last in resultRows when available', () => {
    const part: RxmLeg = {
      status: { available: true, reason: '', run: 'Ended', cap: null, total_steps: 189 },
      value: { Value: { text: '24' } },
    }
    expect(asmResultRows(part)).toEqual([
      { leg: 'asm', label: 'steps', value: '189 instructions' },
      { leg: 'asm', label: 'value', value: '24' },
    ])
    const legs = resultRows({ lambda: lambdaOk, rxm: rxmOk, tm: tmOk, clif: CLIF_ABSENT, asm: part }).map((r) => r.leg)
    expect([...new Set(legs)]).toEqual(['λ', 'rxm', 'TM', 'asm'])
  })
})
