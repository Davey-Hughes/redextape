import type { CellRuleView, StateView, SymbolicTape, TmProgram, TmState } from '../../src/types'

/**
 * Machines for the state diagram's pure modules: `state-groups.test.ts`, `program-level.test.ts`,
 * `local-level.test.ts`; and `ONE_RULE_PROGRAM`, `tmStateOf`, `tmFrame` and the symbolic machines for other files.
 */

/** A rule that touches no tape and goes to state `next`. */
const go = (next: number): CellRuleView => ({ read: [null], write: [null], moves: ['S'], next })

/** A state with one such rule per target, built for instruction `instr`. `halt` accepts; nothing else does. */
export const state = (name: string, instr: number | null, ...next: number[]): StateView => ({
  name,
  accept: name === 'halt',
  rules: next.map(go),
  instr,
})

/**
 * A program of four instructions — `pc0 mov`, `pc1 call f`, `pc2 halt`, and `f: pc3 ret` — **IN THE ORDER THE
 * LOWERING ALLOCATES STATES**: `halt` and the overflow guard first, then every instruction's entry state, then the
 * shared return handler, then the gadgets, each built for the instruction whose entry falls into it.
 *
 *  0 halt                                          runtime
 *  1 overflow                                      the guard: no rule, not accepting — a badge, not a row
 *  2 pc0          -> mv0s1.c                       mov's entry
 *  3 pc1          -> pf2.tag                       call's entry
 *  4 pc2          -> halt                          into a runtime routine
 *  5 pc3          -> ret                           f's `ret`, into the runtime handler
 *  6 ret          -> rf9.p1                        runtime: to the next runtime row, which is NOT a fall-through
 *  7 rf9.p1       -> pc2                           the return lands after the call
 *  8 mv0s1.c      -> mv0s1.d, overflow
 *  9 mv0s1.d      -> pc1                           a fall-through: 0 -> 1
 * 10 pf2.tag      -> pc3                           the call: an arc from 1 to 3
 * 11 mv0s1.c.back -> mv0s1.d                       a second state in sub-step `c`, which the sub-steps list once
 */
const NAMES = [
  'halt',
  'overflow',
  'pc0',
  'pc1',
  'pc2',
  'pc3',
  'ret',
  'rf9.p1',
  'mv0s1.c',
  'mv0s1.d',
  'pf2.tag',
  'mv0s1.c.back',
]
const at = (name: string) => NAMES.indexOf(name)
const built = (name: string, instr: number | null, ...next: string[]) => state(name, instr, ...next.map(at))

export const COMPILED: TmProgram = {
  states: [
    built('halt', null),
    built('overflow', null),
    built('pc0', 0, 'mv0s1.c'),
    built('pc1', 1, 'pf2.tag'),
    built('pc2', 2, 'halt'),
    built('pc3', 3, 'ret'),
    built('ret', null, 'rf9.p1'),
    built('rf9.p1', null, 'pc2'),
    built('mv0s1.c', 0, 'mv0s1.d', 'overflow'),
    built('mv0s1.d', 0, 'pc1'),
    built('pf2.tag', 1, 'pc3'),
    built('mv0s1.c.back', 0, 'mv0s1.d'),
  ],
  alphabet: [],
  tapes: 1,
  width: 4,
  start: at('pc0'),
  listing: ['mov\tr0, a0', 'call\tf', 'halt', 'ret'],
  labels: [['f', 3]],
  symbolic: null,
}

/** A machine small enough to compare by identity, with a state so a `StateIndex` over it is non-empty. */
export const ONE_RULE_PROGRAM: TmProgram = {
  states: [{ name: 'pc0', accept: false, rules: [{ read: ['a'], write: ['b'], moves: ['R'], next: 0 }], instr: null }],
  alphabet: ['a', 'b'],
  tapes: 1,
  width: 8,
  start: 0,
  listing: [],
  labels: [],
  symbolic: null,
}

/**
 * A one-tape frame in state 0 at step 0, its head at `head` and its window `window` from `windowStart`, with no
 * rule and no source node, and `over`'s members on top.
 */
export const tmStateOf = (head: number, windowStart: number, window: string, over: Partial<TmState> = {}): TmState => ({
  state: 0,
  step: 0,
  heads: [head],
  window_start: [windowStart],
  window: [window],
  source_node: null,
  rule: null,
  result: null,
  ...over,
})

/**
 * A one-tape frame in state `state` at step `step`, its head at 0 and its window `symbol` from 0, with no rule and no
 * source node.
 */
export const tmFrame = (state: number, step: number, symbol: string): TmState => ({
  state,
  step,
  heads: [0],
  window_start: [0],
  window: [symbol],
  source_node: null,
  rule: null,
  result: null,
})

/**
 * A symbolic machine with a tape for each of `registers`, one for all of `shared` where it names any, and the six
 * every such machine has, in the order the lowering gives them. State `i` has one rule, which writes the tapes
 * `steps[i]` names and goes to state `i + 1`; the last state is `halt`.
 */
export function symbolicProgram(registers: string[], steps: string[][], shared: string[] = []): TmProgram {
  const symbolic: SymbolicTape[] = [
    ...registers.map((name): SymbolicTape => ({ name, kind: 'register', registers: [] })),
    ...(shared.length === 0 ? [] : [{ name: 'shared', kind: 'shared', registers: shared } satisfies SymbolicTape]),
    ...['pairs', 'boxes'].map((name): SymbolicTape => ({ name, kind: 'count', registers: [] })),
    ...['work', 'stack', 'heap', 'box'].map((name): SymbolicTape => ({ name, kind: 'cells', registers: [] })),
  ]
  const named = (i: number) => (i === steps.length ? 'halt' : `pc${i}`)
  const rule = (writes: string[], next: number) => {
    const parts = writes.map((name) => `${name} := 1`)
    return {
      text: `-> ${[...parts, `goto ${named(next)}`].join(', ')}`,
      parts,
      writes: symbolic.flatMap(({ name }, tape) => (writes.includes(name) ? [tape] : [])),
      next,
    }
  }
  return {
    states: [
      ...steps.map((writes, i) => ({ name: named(i), accept: false, rules: [rule(writes, i + 1)], instr: i })),
      { name: 'halt', accept: true, rules: [], instr: null },
    ],
    alphabet: [],
    tapes: symbolic.length,
    width: null,
    start: 0,
    listing: steps.map((_, i) => named(i)),
    labels: [],
    symbolic,
  }
}

/** The names of a symbolic machine's tapes, in tape order. */
export const tapeNamesOf = (program: TmProgram): string[] => (program.symbolic ?? []).map(({ name }) => name)

/**
 * `program`'s frame at step `step`, in the state of that number and about to fire its rule. A tape is as the machine
 * starts it, its head on its first cell, but for those `tapes` names: a window, or a window with the cell it starts at
 * and the head's.
 */
export function symbolicFrame(
  program: TmProgram,
  step: number,
  tapes: Readonly<Record<string, string | readonly [window: string, start: number, head: number]>> = {},
  over: Partial<TmState> = {},
): TmState {
  const at = (program.symbolic ?? []).map(({ name, kind, registers }) => {
    const first = kind === 'shared' ? registers.map(() => '0').join(' ') : name === 'box' ? '#' : '0'
    const given = tapes[name] ?? (name === 'stack' || name === 'heap' ? '_' : first)
    return typeof given === 'string' ? ([given, 0, 0] as const) : given
  })
  return {
    state: step,
    step,
    heads: at.map(([, , head]) => head),
    window_start: at.map(([, start]) => start),
    window: at.map(([window]) => window),
    source_node: null,
    rule: (program.states[step]?.rules.length ?? 0) > 0 ? 0 : null,
    result: null,
    ...over,
  }
}

/** `1 + 2` as built for the symbolic machine, without its overflow guard: nine tapes, `rr` written by the third. */
export const SYMBOLIC_SUM: TmProgram = symbolicProgram(['rr', 'r0', 'r1'], [['r0'], ['r1'], ['rr'], []])

/** `SYMBOLIC_SUM`'s frames, step 0 to its halt. */
export const SUM_FRAMES: readonly TmState[] = [
  {},
  { r0: '1' },
  { r0: '1', r1: '2' },
  { rr: '3', r0: '1', r1: '2' },
  { rr: '3', r0: '1', r1: '2' },
].map((tapes, step) => symbolicFrame(SYMBOLIC_SUM, step, tapes))
