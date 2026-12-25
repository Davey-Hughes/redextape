import { describe, expect, it } from 'vitest'
import init, { compile, tapeNames } from '../../../pkg/redextape_wasm.js'
import { SYMBOLIC } from '../../src/flag-keys'
import { FRAME_BYTES, RXM_WINDOW, SPAN_WIRE_BYTES } from '../../src/protocol'
import { decorationRanges } from '../../src/spans'
import type {
  CellRuleView,
  LambdaState,
  RxmState,
  RxmWindow,
  SymbolicRuleView,
  TmProgram,
  TmState,
} from '../../src/types'

/**
 * THE `types.ts` SHAPES THIS FILE READS ARE MEASURED HERE, NOT DESIGNED. `pkg`'s generated declarations
 * type each method's return as `any`, so the only thing standing between a wrong TypeScript type and a
 * runtime surprise is a test that reads the value out of a real browser.
 */
type Session = {
  lambdaState(byteBudget: number): LambdaState
  tmProgram(): TmProgram
  tmState(radius: number): TmState
  rxmState(window: RxmWindow): RxmState
  rxmValue(): unknown
  stepRxm(): boolean
  runLambda(budget: number): string
  lambdaValue(): unknown
  tmValue(): unknown
  stepTm(): boolean
  tapeSlice(tape: number, from: number, to: number): string[]
  free(): void
}

describe('wire shapes', () => {
  it('tapeNames is five strings in tape order', async () => {
    await init()
    const names = tapeNames() as string[]
    expect(names).toEqual(['REG', 'WORK', 'STACK', 'HEAP', 'BOX'])
  })

  // A λ FRAME'S SPANS ARE ONE BYTE STRING, `SPAN_WIRE_BYTES` A SPAN (`viewmodel.rs`'s `LambdaState.spans`). An array of
  // `[Span, TokenClass]` tuples would fail the type; bytes of the wrong layout would fail the read.
  it('a λ frame’s spans arrive as one byte string that reads back as ranges', async () => {
    await init()
    const { session } = compile('let x: Nat = 40; x + 2', 'unary') as { session: Session | null }
    expect(session).not.toBeNull()
    if (!session) return
    const frame = session.lambdaState(FRAME_BYTES)
    expect(frame.spans).toBeInstanceOf(Uint8Array)
    expect(frame.spans.byteLength % SPAN_WIRE_BYTES).toBe(0)
    const ranges = decorationRanges(frame.spans, frame.text)
    expect(ranges.length, 'every span reads back as a range').toBe(frame.spans.byteLength / SPAN_WIRE_BYTES)
    expect(ranges.length).toBeGreaterThan(3)
    for (const r of ranges) expect(r.to).toBeLessThanOrEqual(frame.text.length)
    session.free()
  })

  it('tmProgram and tmState arrive in the shapes types.ts declares', async () => {
    await init()
    const { session } = compile('let x: Nat = 40; x + 2', 'unary') as { session: Session | null }
    expect(session).not.toBeNull()
    if (!session) return

    const program = session.tmProgram()
    expect(program.tapes).toBe(5)
    expect(program.width).toBe(64)
    expect(program.symbolic, 'a unary machine has none, and says so with a null').toBeNull()
    expect(program.states.length).toBe(123)
    expect(typeof program.states[0]?.name).toBe('string')
    expect(typeof program.states[0]?.accept).toBe('boolean')
    expect(Array.isArray(program.alphabet)).toBe(true)
    expect(program.alphabet.every((a) => typeof a === 'string')).toBe(true)
    expect(typeof program.start).toBe('number')

    // A rule's `read`/`write` are `Option<Symbol>` per tape — wildcards arrive as null, NOT undefined,
    // because `to_value` sets `serialize_missing_as_null`.
    const ruled = program.states.find((s) => s.rules.length > 0)
    expect(ruled).toBeDefined()
    const rule = ruled?.rules[0] as CellRuleView | undefined
    expect(rule?.read.length).toBe(5)
    expect(rule?.write.length).toBe(5)
    expect(rule?.moves.length).toBe(5)
    expect(rule?.read.every((r) => r === null || typeof r === 'string')).toBe(true)
    expect(rule?.write.every((w) => w === null || typeof w === 'string')).toBe(true)
    // The comment above claims a wildcard arrives as `null`. Assert one actually does, or the
    // null-or-string checks would pass on a rule that happens to touch all five tapes.
    expect(rule?.read.some((r) => r === null) || rule?.write.some((w) => w === null)).toBe(true)
    expect(rule?.moves.every((m) => m === 'L' || m === 'R' || m === 'S')).toBe(true)
    expect(typeof rule?.next).toBe('number')

    // The cursor starts at step 0 — `compile` ran the TM leg, but the CURSOR is untouched.
    const first = session.tmState(40)
    expect(typeof first.state).toBe('number')
    expect(first.step).toBe(0)
    expect(first.window.length).toBe(5)
    expect(first.heads.length).toBe(5)
    expect(first.heads.every((h) => typeof h === 'number')).toBe(true)
    expect(first.window_start.length).toBe(5)
    expect(first.window_start.every((w) => typeof w === 'number')).toBe(true)
    // snake_case survives: serde does not rename.
    expect('window_start' in first).toBe(true)
    expect('source_node' in first).toBe(true)
    expect(first.source_node === null || typeof first.source_node === 'number').toBe(true)
    // `rule` INDEXES `states[state].rules`, and a bare `typeof === 'number'` would pass on an index
    // that points nowhere. Resolve it.
    expect('rule' in first).toBe(true)
    expect(first.rule === null || typeof first.rule === 'number').toBe(true)
    if (first.rule !== null) {
      const rules = program.states[first.state]?.rules ?? []
      expect(first.rule).toBeLessThan(rules.length)
      expect(rules[first.rule]).toBeDefined()
    }

    session.stepTm()
    const second = session.tmState(40)
    expect(second.step).toBe(1)
    // The contract `viewmodel_contract.rs`'s `rule_names_the_transition_the_next_step_actually_takes`
    // pins in Rust, re-checked across the boundary: the rule named BEFORE a step is the transition
    // that step takes. A serializer that dropped or shifted the field would satisfy every type check
    // above and fail here.
    const beforeStep = session.tmState(40)
    if (beforeStep.rule !== null) {
      // SOUND ONLY BECAUSE THIS RUN NEVER APPROACHES `TM_DEFAULT_CAPS`. `viewmodel.rs`'s doc on `rule`
      // says plainly that `Some` does not promise the cursor will step — the step/cell caps are checked
      // before the rule match, so at a spent cap this field can name a transition that never fires. `let
      // x: Nat = 40; x + 2` halts in a couple thousand δ-steps, far short of the default caps, so `stepTm()`
      // below always takes the named rule in practice. A fixture that grew toward the caps, or caps
      // tightened below its step count, could make this branch's assumption false without `rule` itself
      // being wrong.
      const expected = program.states[beforeStep.state]?.rules[beforeStep.rule]?.next
      session.stepTm()
      expect(session.tmState(40).state).toBe(expected)
    }
    // A TAPE'S WINDOW IS ONE STRING, HERE A CELL A CHARACTER (`viewmodel.rs`'s `TmState.window`; `Symbol` is `char` in
    // Rust). Iterating an array of one-character strings would pass a check made cell by cell, so the type is the
    // check.
    expect(second.window.map((tape) => typeof tape)).toEqual(['string', 'string', 'string', 'string', 'string'])
    expect(second.window[0]?.length).toBeGreaterThan(0)

    session.free()
  })

  it('a symbolic machine’s program, frame and tape slice arrive in the shapes types.ts declares', async () => {
    await init()
    const { session } = compile('let x: Nat = 40; [x, x + 2]', SYMBOLIC) as { session: Session | null }
    expect(session).not.toBeNull()
    if (!session) return

    const program = session.tmProgram()
    expect(program.width, 'cells with no width, said with a null').toBeNull()
    const tapes = program.symbolic ?? []
    expect(tapes.length).toBe(program.tapes)
    const rr = tapes.findIndex((tape) => tape.name === 'rr')
    expect(tapes[rr]).toEqual({ name: 'rr', kind: 'register', registers: [] })
    expect(tapes.slice(-4).map(({ name, kind }) => [name, kind])).toEqual([
      ['work', 'cells'],
      ['stack', 'cells'],
      ['heap', 'cells'],
      ['box', 'cells'],
    ])

    const rules = program.states.flatMap((state) => state.rules) as SymbolicRuleView[]
    expect(Object.keys(rules[0] ?? {}).sort()).toEqual(['next', 'parts', 'text', 'writes'])
    for (const rule of rules) {
      expect(typeof rule.text).toBe('string')
      expect(rule.parts.every((part) => typeof part === 'string')).toBe(true)
      expect(rule.writes.every((tape) => tape < tapes.length)).toBe(true)
      expect(program.states[rule.next]).toBeDefined()
    }

    while (session.stepTm()) {}
    const last = session.tmState(40)
    expect(last.window.length).toBe(tapes.length)
    // A WINDOW'S CELLS STAND A SPACE APART, each a whole number, and a slice of the same cells is a string each.
    const cells = last.window.map((window) => window.split(' '))
    expect(cells[rr]?.length).toBe(1)
    expect(cells[tapes.findIndex((tape) => tape.name === 'heap')]).toEqual(expect.arrayContaining(['40', '42']))
    const slices = cells.map(({ length }, tape) => {
      const from = last.window_start[tape] ?? 0
      return session.tapeSlice(tape, from, from + length)
    })
    expect(slices).toEqual(cells)
    expect(session.tmValue()).toEqual({ Value: { text: '[40, 42]' } })
    session.free()
  })

  it('renders signed Int words and agrees on -42 across λ, rxm and binary TM', async () => {
    await init()
    const { session } = compile('let x = -40; x - 2', 'binary') as { session: Session | null }
    expect(session).not.toBeNull()
    if (!session) return
    while (session.stepRxm()) {}
    const locals = session.rxmState(RXM_WINDOW).locals
    expect(locals).toContainEqual({ word: '-40', tag: 'Signed' })
    expect(session.rxmValue()).toEqual({ Value: { text: '-42' } })
    expect(session.runLambda(10_000)).toBe('Ended')
    expect(session.lambdaValue()).toEqual({ Value: { text: '-42' } })
    while (session.stepTm()) {}
    expect(session.tmValue()).toEqual({ Value: { text: '-42' } })
    session.free()
  })
})
