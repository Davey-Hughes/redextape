import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import { compile, initSync, type Session } from '../../../pkg/redextape_wasm.js'
import { EXAMPLE_GROUPS } from '../../src/examples'
import type { LanguageId } from '../../src/lsp-protocol'
import {
  centredScrollTop,
  Follow,
  firstRow,
  focusedRows,
  highlight,
  type LineRow,
  linkedRows,
  ownScroll,
  ROW_HEIGHT,
  restoreScroll,
  StateIndex,
} from '../../src/state-table'
import type { CellRuleView, StateView, SymbolicRuleView, TmProgram, TmState } from '../../src/types'
import { tmStateOf } from './tm-machines'

const rule = (next: number): CellRuleView => ({
  read: [null, 'a', null, null, null],
  write: ['b', null, null, null, null],
  moves: ['R', 'S', 'S', 'S', 'L'],
  next,
})

const st = (name: string, rules: number, accept = false): StateView => ({
  name,
  accept,
  rules: Array.from({ length: rules }, (_, i) => rule(i)),
  instr: null,
})

// 3 rules, then 0 (a `halt`-shaped state), then 2, then 1 => rows 0..9
//   0 s0        4 s1(halt)   5 s2        8 s3
//   1 s0.r0                  6 s2.r0     9 s3.r0
//   2 s0.r1                  7 s2.r1
//   3 s0.r2
const program = (): TmProgram => ({
  states: [st('s0', 3), st('s1', 0, true), st('s2', 2), st('s3', 1)],
  alphabet: ['a', 'b'],
  tapes: 5,
  width: 64,
  start: 0,
  listing: [],
  labels: [],
  symbolic: null,
})

const frame = (over: Partial<TmState> = {}): TmState => tmStateOf(0, 0, 'a', over)

describe('StateIndex', () => {
  it('counts one row per state plus one per rule', () => {
    expect(new StateIndex(program()).rowCount).toBe(10)
  })

  it('places each state header at its prefix sum', () => {
    const i = new StateIndex(program())
    expect([0, 1, 2, 3].map((s) => i.rowOfState(s))).toEqual([0, 4, 5, 8])
  })

  // EVERY BOUNDARY, because `i === rowStart[s]` is one comparison away from rendering every state's
  // rule 0 as a header, and a spot check in the middle of a block would not see it.
  it('resolves a header row, its first rule, and its last rule', () => {
    const i = new StateIndex(program())
    expect(i.row(0)).toMatchObject({ kind: 'state', id: 0, name: 's0', accept: false })
    expect(i.row(1)).toMatchObject({ kind: 'rule', stateId: 0, ruleIndex: 0 })
    expect(i.row(3)).toMatchObject({ kind: 'rule', stateId: 0, ruleIndex: 2 })
  })

  it('resolves the row after a state block as the NEXT state header, not a fourth rule', () => {
    expect(new StateIndex(program()).row(4)).toMatchObject({ kind: 'state', id: 1, name: 's1', accept: true })
  })

  it('gives a zero-rule state exactly one row, and the next state starts immediately after', () => {
    const i = new StateIndex(program())
    expect(i.row(4)).toMatchObject({ kind: 'state', id: 1 })
    expect(i.row(5)).toMatchObject({ kind: 'state', id: 2 })
  })

  it('resolves the first and last rows of the whole table', () => {
    const i = new StateIndex(program())
    expect(i.row(0)).toMatchObject({ kind: 'state', id: 0 })
    expect(i.row(9)).toMatchObject({ kind: 'rule', stateId: 3, ruleIndex: 0 })
  })

  it('answers null outside the table rather than throwing or clamping', () => {
    const i = new StateIndex(program())
    expect(i.row(-1)).toBeNull()
    expect(i.row(10)).toBeNull()
  })

  it("carries a rule's fields through unchanged, wildcards included", () => {
    const r = new StateIndex(program()).row(1)
    expect(r).toMatchObject({
      kind: 'rule',
      read: [null, 'a', null, null, null],
      write: ['b', null, null, null, null],
      moves: ['R', 'S', 'S', 'S', 'L'],
      next: 0,
    })
  })

  it('reports an empty table for a program with no states', () => {
    const i = new StateIndex({ ...program(), states: [] })
    expect(i.rowCount).toBe(0)
    expect(i.row(0)).toBeNull()
  })

  // The binary search must be O(log n), and correct at scale is the half a test can check.
  it('resolves correctly at 33,699 states, which is list60', () => {
    const states = Array.from({ length: 33_699 }, (_, s) => st(`s${s}`, 2))
    const i = new StateIndex({ ...program(), states })
    expect(i.rowCount).toBe(33_699 * 3)
    expect(i.rowOfState(33_698)).toBe(33_698 * 3)
    expect(i.row(33_698 * 3)).toMatchObject({ kind: 'state', id: 33_698 })
    expect(i.row(33_698 * 3 + 2)).toMatchObject({ kind: 'rule', stateId: 33_698, ruleIndex: 1 })
  })
})

/**
 * A SYMBOLIC MACHINE'S LIST, IN BOTH ITS FORMS. State `pc0` has a rule of every shape: a condition with what it does, a
 * condition alone, two writes and a move with no condition, and nothing but a `goto`. `halt` accepts, and `stuck` has
 * no rule and does not.
 *
 * compact                     split
 *   0-3 pc0, a line a rule      0-2 rule 0   3 rule 1   4-6 rule 2   7 rule 3
 *   4   halt                    8   halt
 *   5   pc1                     9   pc1
 *   6   stuck                   10  stuck
 */
describe('a symbolic machine’s lines', () => {
  const symbolicRule = (parts: string[], next: number, text: string): SymbolicRuleView => ({
    text,
    parts,
    writes: [],
    next,
  })
  const RULES = [
    symbolicRule(['if r3 == 0', 'r0 := 1', 'move stack L'], 2, 'if r3 == 0 -> r0 := 1, move stack L, goto pc1'),
    symbolicRule(['if r3 == 1'], 1, 'if r3 == 1 -> goto halt'),
    symbolicRule(['r0 := r1', 'stack := _', 'move stack R'], 0, '-> r0 := r1, stack := _, move stack R, goto pc0'),
    symbolicRule([], 1, '-> goto halt'),
  ]
  const machine: TmProgram = {
    ...program(),
    states: [
      { ...st('pc0', 0), rules: RULES },
      st('halt', 0, true),
      { ...st('pc1', 0), rules: [symbolicRule(['r1 := 2'], 1, '-> r1 := 2, goto halt')] },
      st('stuck', 0),
    ],
    symbolic: [],
  }
  const index = (form: 'compact' | 'split') => new StateIndex(machine, form)
  const lines = (i: StateIndex) => Array.from({ length: i.rowCount }, (_, at) => i.row(at) as LineRow)
  /** A line as it is drawn: the name, the condition, what it does (`>` before it under a condition), the `goto`. */
  const drawn = ({ name, condition, does, conditioned, next }: LineRow) =>
    [name ?? '', condition ?? '', does === '' ? '' : `${conditioned ? '> ' : ''}${does}`, next ?? ''].join('|')

  it('is compact unless it is told otherwise', () => {
    expect(lines(new StateIndex(machine))).toEqual(lines(index('compact')))
  })

  it('gives each rule one line in compact, its state’s name on the first', () => {
    expect(lines(index('compact')).map(drawn)).toEqual([
      'pc0|if r3 == 0|> r0 := 1, move stack L|2',
      '|if r3 == 1||1',
      '||r0 := r1, stack := _, move stack R|0',
      '|||1',
      'halt|||',
      'pc1||r1 := 2|1',
      'stuck|||',
    ])
  })

  it('gives each part of a rule a line in split, the next state on its last', () => {
    expect(lines(index('split')).map(drawn)).toEqual([
      'pc0|if r3 == 0||',
      '||> r0 := 1|',
      '||> move stack L|2',
      '|if r3 == 1||1',
      '||r0 := r1|',
      '||stack := _|',
      '||move stack R|0',
      '|||1',
      'halt|||',
      'pc1||r1 := 2|1',
      'stuck|||',
    ])
  })

  it('gives a rule’s whole text on its first line alone, and says which state accepts', () => {
    for (const form of ['compact', 'split'] as const) {
      const texts = lines(index(form)).flatMap(({ text }) => (text === null ? [] : [text]))
      expect(texts, form).toEqual([...RULES.map(({ text }) => text), '-> r1 := 2, goto halt'])
      const accepts = lines(index(form)).flatMap((l) => (l.accept ? [l.name] : []))
      expect(accepts, form).toEqual(['halt'])
    }
  })

  it('answers null outside the list in both forms', () => {
    for (const form of ['compact', 'split'] as const) {
      expect(index(form).row(-1), form).toBeNull()
      expect(index(form).row(index(form).rowCount), form).toBeNull()
    }
  })

  it('marks the current state’s first line and every line of the next rule', () => {
    expect(highlight(index('compact'), frame({ state: 0, rule: 0 }))).toEqual({
      stateRow: 0,
      rule: { first: 0, last: 0 },
    })
    expect(highlight(index('compact'), frame({ state: 0, rule: 2 }))).toEqual({
      stateRow: 0,
      rule: { first: 2, last: 2 },
    })
    expect(highlight(index('split'), frame({ state: 0, rule: 0 }))).toEqual({
      stateRow: 0,
      rule: { first: 0, last: 2 },
    })
    expect(highlight(index('split'), frame({ state: 0, rule: 2 }))).toEqual({
      stateRow: 0,
      rule: { first: 4, last: 6 },
    })
    expect(highlight(index('split'), frame({ state: 2, rule: 0 }))).toEqual({
      stateRow: 9,
      rule: { first: 9, last: 9 },
    })
    expect(highlight(index('split'), frame({ state: 1, rule: null }))).toEqual({ stateRow: 8, rule: null })
  })

  it('links every line of a state and focuses its first', () => {
    expect([...linkedRows(index('compact'), [0, 2])]).toEqual([0, 1, 2, 3, 5])
    expect([...linkedRows(index('split'), [0, 2])]).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 9])
    expect([...linkedRows(index('split'), [1, 99])]).toEqual([8])
    expect([...focusedRows(index('compact'), [0, 2, 99])]).toEqual([0, 5])
    expect([...focusedRows(index('split'), [0, 2, 99])]).toEqual([0, 9])
  })

  it('says where a line’s rule stands in the other form', () => {
    const [compact, split] = [index('compact'), index('split')]
    const across = (from: StateIndex, to: StateIndex) => lines(from).map((line) => to.rowLike(line))
    expect(across(compact, split)).toEqual([0, 3, 4, 7, 8, 9, 10])
    expect(across(split, compact)).toEqual([0, 0, 0, 1, 2, 2, 2, 3, 4, 5, 6])
  })

  it('draws a unary or binary machine’s table the same whatever the form', () => {
    const [compact, split] = [new StateIndex(program(), 'compact'), new StateIndex(program(), 'split')]
    expect(split.rowCount).toBe(10)
    for (let i = 0; i < 10; i += 1) expect(split.row(i)).toEqual(compact.row(i))
  })

  describe('of the examples', () => {
    beforeAll(() => {
      initSync({ module: readFileSync(fileURLToPath(new URL('../../../pkg/redextape_wasm_bg.wasm', import.meta.url))) })
    })
    const compiled = (id: string, language: LanguageId): TmProgram => {
      const source = EXAMPLE_GROUPS.flatMap((g) => g.examples).find((e) => e.id === id && e.language === language)
      const { session } = compile(source?.text ?? '', 'symbolic', null, language) as { session: Session | null }
      if (session === null) throw new Error(`no session for ${id}`)
      const built = session.tmProgram() as TmProgram
      session.free()
      return built
    }

    it.each([
      { id: 'sum-to', language: 'redextape', compact: 54, split: 108 },
      { id: 'map-fold', language: 'redextape_ml', compact: 2603, split: 4899 },
    ] as const)(
      'are $compact in compact and $split in split for $id, each line its rule’s',
      ({ id, language, ...counts }) => {
        const built = compiled(id, language)
        for (const form of ['compact', 'split'] as const) {
          const i = new StateIndex(built, form)
          expect(i.rowCount, form).toBe(counts[form])
          // A WALK OF THE WHOLE PROGRAM, WHICH THE INDEX DOES NOT TAKE, holds the row at every index.
          const walked = built.states.flatMap((state, stateId) =>
            state.rules.length === 0
              ? [[stateId, null, 0]]
              : state.rules.flatMap((rule, ruleIndex) => {
                  const parts = 'parts' in rule ? rule.parts.length : 0
                  return Array.from({ length: form === 'split' ? Math.max(parts, 1) : 1 }, () => [
                    stateId,
                    ruleIndex,
                    rule.next,
                  ])
                }),
          )
          const rows = lines(i)
          expect(
            rows.map((l) => [l.stateId, l.ruleIndex]),
            form,
          ).toEqual(walked.map(([s, r]) => [s, r]))
          for (const [at, l] of rows.entries()) {
            const [state, rule] = walked[at] ?? []
            const [before, after] = [walked[at - 1], walked[at + 1]]
            const starts = before?.[0] !== state
            const ends = after?.[0] !== state || after?.[1] !== rule
            expect([l.name !== null, l.next], `${form} ${at}`).toEqual([
              starts,
              rule === null || !ends ? null : walked[at]?.[2],
            ])
          }
        }
      },
    )
  })
})

describe('highlight', () => {
  it('names the state header row and the rule row beneath it', () => {
    const i = new StateIndex(program())
    expect(highlight(i, frame({ state: 2, rule: 1 }))).toEqual({ stateRow: 5, rule: { first: 7, last: 7 } })
  })

  it('names the header alone when no rule matches', () => {
    const i = new StateIndex(program())
    expect(highlight(i, frame({ state: 1, rule: null }))).toEqual({ stateRow: 4, rule: null })
  })

  it('highlights nothing without a frame', () => {
    expect(highlight(new StateIndex(program()), null)).toBeNull()
  })
})

describe('centredScrollTop', () => {
  // Same numbers as `Follow`'s "centres the current row" test below, so the two are visibly answering
  // the same question: row 100 of 24px, 240px viewport: centre puts its top at 2400 - 120 + 12 = 2292.
  it('centres a row, not the top of a row', () => {
    expect(centredScrollTop(100, 24, 240, 10_000)).toBe(2292)
  })

  // Without `+ Math.floor(rowHeight / 2)` this would be 2280 — the row's top edge at the viewport's
  // centre, not the row's own centre. An odd row height makes the `Math.floor` in that term load-bearing
  // too: 24 -> 12 exactly, 25 -> 12 (not 12.5).
  it('the middle-of-row term is not the row height itself', () => {
    expect(centredScrollTop(100, 24, 240, 10_000)).not.toBe(100 * 24 - 120)
    expect(centredScrollTop(100, 25, 240, 10_000)).toBe(100 * 25 - 120 + 12)
  })

  it('clamps the target at both ends rather than scrolling out of the document', () => {
    expect(centredScrollTop(0, 24, 240, 10_000)).toBe(0)
    expect(centredScrollTop(416, 24, 240, 10_000)).toBe(10_000 - 240)
  })

  // A LINK SCROLL AND A FOLLOW SCROLL MUST AGREE. Sharing this function is what makes them the same
  // number, checked here directly rather than only through each caller's own test.
  it('agrees with a following `Follow.targetScrollTop` for the same row', () => {
    const f = new Follow()
    expect(f.targetScrollTop(250, 24, 300, 50_000)).toBe(centredScrollTop(250, 24, 300, 50_000))
    expect(f.targetScrollTop(250, 24, 300, 50_000, 261)).toBe(centredScrollTop(250, 24, 300, 50_000, 261))
  })

  // TWELVE ROWS IN A 301 PX VIEWPORT: rows 9 to 20 span 216 to 504 px, so their middle, 360, goes to the viewport's
  // middle, 150, and the block shows whole, 6 px from the top and 7 from the bottom. Centred on its sixth row, row 14,
  // the box would scroll to 336 - 150 + 12 = 198, and row 20 end at 504 - 198 = 306, past the viewport's 301.
  it('centres a block of rows as a whole, and puts the first at the top of a viewport it overflows', () => {
    expect(centredScrollTop(9, 24, 301, 10_000, 20)).toBe(210)
    expect(centredScrollTop(9, 24, 287, 10_000, 20)).toBe(9 * 24)
    expect(centredScrollTop(100, 24, 240, 10_000, 100)).toBe(centredScrollTop(100, 24, 240, 10_000))
    expect(centredScrollTop(410, 24, 240, 10_000, 415)).toBe(10_000 - 240)
  })
})

describe('Follow', () => {
  it('follows by default and centres the current row', () => {
    const f = new Follow()
    expect(f.following).toBe(true)
    // row 100 of 24px, 240px viewport: centre puts its top at 2400 - 120 + 12 = 2292.
    expect(f.targetScrollTop(100, 24, 240, 10_000)).toBe(2292)
  })

  it('clamps the target at both ends rather than scrolling out of the document', () => {
    const f = new Follow()
    expect(f.targetScrollTop(0, 24, 240, 10_000)).toBe(0)
    expect(f.targetScrollTop(416, 24, 240, 10_000)).toBe(10_000 - 240)
  })

  it('proposes nothing once detached', () => {
    const f = new Follow()
    f.onScroll(500)
    expect(f.following).toBe(false)
    expect(f.targetScrollTop(100, 24, 240, 10_000)).toBeNull()
  })

  // THE TRAP IN THIS FILE. Following SETS scrollTop, the browser fires `scroll` for it, and a naive
  // handler reads its own write as the user taking control — so following detaches on the first frame
  // and never works again. Nothing about it looks broken; the table simply stops following.
  it('does not detach on the scroll event its own write caused', () => {
    const f = new Follow()
    const top = f.targetScrollTop(100, 24, 240, 10_000)
    expect(top).not.toBeNull()
    if (top === null) return
    f.onProgrammaticScroll(top)
    f.onScroll(top)
    expect(f.following).toBe(true)
  })

  it('still detaches on a real scroll that follows a programmatic one', () => {
    const f = new Follow()
    f.onProgrammaticScroll(2292)
    f.onScroll(2292)
    f.onScroll(40)
    expect(f.following).toBe(false)
  })

  // THE TOLERANCE'S MAGNITUDE, tested directly. A trap test that only ever checks an exact echo (diff
  // 0) passes even with a tolerance of 0 — this is the test that makes "half a row" load-bearing.
  it('does not detach on an echo that lands a few pixels off the requested position', () => {
    const f = new Follow()
    f.onProgrammaticScroll(1000)
    f.onScroll(1005)
    expect(f.following).toBe(true)
  })

  it('detaches on a scroll that lands more than half a row from the requested position', () => {
    const f = new Follow()
    f.onProgrammaticScroll(1000)
    f.onScroll(1000 + ROW_HEIGHT / 2 + 1)
    expect(f.following).toBe(false)
  })

  // A second `scroll` event for the SAME write is plausible under smooth scrolling, layout reflow, or a
  // browser that does not coalesce. The first echo must not clear `#expected` and leave the second to
  // fall into the detach branch — that is the exact failure this class exists to prevent, one layer down.
  it('absorbs a second echo for the same programmatic write', () => {
    const f = new Follow()
    f.onProgrammaticScroll(1000)
    f.onScroll(1000)
    f.onScroll(1000)
    expect(f.following).toBe(true)
  })

  // A BOX THAT GROWS PAST ITS CONTENT HAS ITS SCROLL CLAMPED, and the browser reports the clamp as a scroll a frame
  // later. Read as a user's, it would detach a following view every time a panel beside it closed.
  it('does not detach on the scroll a resize clamped', () => {
    const f = new Follow()
    f.onProgrammaticScroll(280)
    f.onScroll(280)
    f.onResize(0)
    f.onScroll(0)
    expect(f.following).toBe(true)
  })

  it('still detaches on a real scroll after a resize that moved nothing', () => {
    const f = new Follow()
    f.onProgrammaticScroll(280)
    f.onScroll(280)
    f.onResize(280)
    f.onScroll(40)
    expect(f.following).toBe(false)
  })

  it('detaches on demand, and an echo still expected does not hold it', () => {
    const f = new Follow()
    f.onProgrammaticScroll(1000)
    f.detach()
    expect(f.following).toBe(false)
    f.onScroll(1000)
    expect(f.following).toBe(false)
    expect(f.targetScrollTop(100, 24, 240, 10_000)).toBeNull()
  })

  it('reattaches on demand', () => {
    const f = new Follow()
    f.onScroll(500)
    f.attach()
    expect(f.following).toBe(true)
    expect(f.targetScrollTop(100, 24, 240, 10_000)).toBe(2292)
  })
})

describe('linkedRows', () => {
  // s2's block (rows 5-7) is NOT contiguous with row 0 — s0's block (0-3) sits ahead of it and s1's
  // single header row (4) sits between. A `linkedRows` that ignored `rowOfState` and always started
  // scanning at row 0 would still pass a test that only ever linked s0.
  it('covers each linked state header and every one of its rule rows', () => {
    const i = new StateIndex(program())
    expect([...linkedRows(i, [0])].sort((x, y) => x - y)).toEqual([0, 1, 2, 3])
    expect([...linkedRows(i, [2])].sort((x, y) => x - y)).toEqual([5, 6, 7])
    expect([...linkedRows(i, [0, 3])].sort((x, y) => x - y)).toEqual([0, 1, 2, 3, 8, 9])
  })

  it('is a single row for a state with no rules', () => {
    const i = new StateIndex(program())
    expect([...linkedRows(i, [1])]).toEqual([4])
  })

  it('is empty for no states, and ignores a state id past the end', () => {
    const i = new StateIndex(program())
    expect(linkedRows(i, []).size).toBe(0)
    expect(linkedRows(i, [99]).size).toBe(0)
    expect(linkedRows(i, [-1]).size).toBe(0)
  })

  // A LINK NAMES WHOLE BLOCKS, of thousands of rows in a compiled machine, and `row` searches for each row's state
  // and builds the row: the block is read off the index.
  it('builds no row to find a block', () => {
    const i = new StateIndex(program())
    const row = vi.spyOn(i, 'row')
    expect(linkedRows(i, [0, 2, 3]).size).toBe(9)
    expect(row).not.toHaveBeenCalled()
  })
})

describe('firstRow', () => {
  it('is the least of the rows whatever their order, and nothing of none', () => {
    expect(firstRow(new Set([7, 4, 9]))).toBe(4)
    expect(firstRow([0])).toBe(0)
    expect(firstRow([])).toBeNull()
  })
})

describe('StateIndex.rowsOfState', () => {
  it('spans a state header and its rules, and is nothing for an id that is no state', () => {
    const i = new StateIndex(program())
    expect([0, 1, 2, 3].map((s) => i.rowsOfState(s))).toEqual([
      { first: 0, last: 3 },
      { first: 4, last: 4 },
      { first: 5, last: 7 },
      { first: 8, last: 9 },
    ])
    expect([-1, 4, 99, 0.5].map((s) => i.rowsOfState(s))).toEqual([null, null, null, null])
  })
})

describe('focusedRows', () => {
  // THE DISCRIMINATING TEST. If `focusedRows` regressed to reuse `linkedRows`'s full-block logic
  // verbatim, this still passes for s1 (below, a zero-rule state where header-only and full-block
  // coincide) but fails here: s0's block is rows 0-3, and a full-block answer would be
  // `[0, 1, 2, 3]`, not `[0]`.
  it('marks only the state header of a multi-rule block, not its rules', () => {
    const i = new StateIndex(program())
    expect([...focusedRows(i, [0])]).toEqual([0])
    expect([...focusedRows(i, [2])]).toEqual([5])
  })

  it('marks the header of a zero-rule state, same row linkedRows would cover', () => {
    const i = new StateIndex(program())
    expect([...focusedRows(i, [1])]).toEqual([4])
  })

  it('marks each header of several disjoint states, not just the first', () => {
    const i = new StateIndex(program())
    expect([...focusedRows(i, [0, 3])].sort((x, y) => x - y)).toEqual([0, 8])
  })

  // THE COMMON CASE (`link-status.ts`'s own doc measures it) — a focus naming a node with no TM block
  // arrives here as an empty `states` array, not an edge case to special-case away. An empty `Set` is
  // the correct, unremarkable answer.
  it('marks no row when the focus names a node with no TM block', () => {
    const i = new StateIndex(program())
    expect(focusedRows(i, []).size).toBe(0)
  })

  it('ignores a state id past the end rather than throwing or marking row 0', () => {
    const i = new StateIndex(program())
    expect(focusedRows(i, [99]).size).toBe(0)
  })
})

/**
 * A WRITE TO A BOX'S SCROLL FROM OUTSIDE THE BOX — `pane-host.ts` puts a view's scroll positions back after a rebuild
 * of the layout. The box here is a stand-in with the two properties the write touches, and `limit` is how far its
 * content lets it scroll, as a browser clamps a write. `tests/browser/follow-kept.test.ts` has the real boxes.
 */
describe('restoreScroll', () => {
  const boxOf = (limit: number): Element => {
    let top = 0
    return {
      scrollLeft: 0,
      get scrollTop() {
        return top
      },
      set scrollTop(v: number) {
        top = Math.min(v, limit)
      },
    } as unknown as Element
  }

  it('writes both positions', () => {
    const box = boxOf(10_000)
    restoreScroll(box, 300, 7)
    expect(box.scrollTop).toBe(300)
    expect(box.scrollLeft).toBe(7)
  })

  it('tells the box’s Follow of the write, so the scroll it causes does not detach it', () => {
    const box = boxOf(10_000)
    const f = new Follow()
    ownScroll(box, f)
    restoreScroll(box, 300, 0)
    f.onScroll(300)
    expect(f.following).toBe(true)
  })

  // WHAT THE CASE ABOVE WOULD PASS WITHOUT: a `Follow` that is told nothing reads the same scroll as the user's.
  it('tells no Follow that does not own the box', () => {
    const f = new Follow()
    restoreScroll(boxOf(10_000), 300, 0)
    f.onScroll(300)
    expect(f.following).toBe(false)
  })

  it('tells the Follow where a clamped write landed', () => {
    const box = boxOf(250)
    const f = new Follow()
    ownScroll(box, f)
    restoreScroll(box, 300, 0)
    expect(box.scrollTop, 'precondition: the write was clamped by more than the echo’s tolerance').toBe(250)
    f.onScroll(250)
    expect(f.following).toBe(true)
  })

  it('leaves a box the user scrolled not following', () => {
    const box = boxOf(10_000)
    const f = new Follow()
    ownScroll(box, f)
    f.onScroll(120)
    expect(f.following, 'precondition: the user’s scroll detached it').toBe(false)
    restoreScroll(box, 120, 0)
    f.onScroll(120)
    expect(f.following).toBe(false)
  })

  // A TM TAPE ROW FOLLOWS SIDEWAYS: its `Follow` hears the left position, and a top of 0 told in its place would read
  // the restored scroll as the user's.
  describe('for a box that follows sideways', () => {
    const sideways = (limit: number): Element => {
      let left = 0
      return {
        scrollTop: 0,
        get scrollLeft() {
          return left
        },
        set scrollLeft(v: number) {
          left = Math.min(v, limit)
        },
      } as unknown as Element
    }

    it('tells its Follow of the left position', () => {
      const box = sideways(10_000)
      const f = new Follow()
      ownScroll(box, f, 'left')
      restoreScroll(box, 0, 300)
      expect(box.scrollLeft).toBe(300)
      f.onScroll(300)
      expect(f.following).toBe(true)
    })

    it('tells its Follow where a clamped write landed', () => {
      const box = sideways(250)
      const f = new Follow()
      ownScroll(box, f, 'left')
      restoreScroll(box, 0, 300)
      expect(box.scrollLeft, 'precondition: the write was clamped by more than the echo’s tolerance').toBe(250)
      f.onScroll(250)
      expect(f.following).toBe(true)
    })
  })
})
