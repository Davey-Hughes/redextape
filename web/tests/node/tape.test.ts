import { describe, expect, it } from 'vitest'
import {
  regCells,
  regsLabel,
  resultField,
  resultRuns,
  resultTape,
  tapeLabel,
  tapeRows,
  writtenTapes,
} from '../../src/tape'
import type { TmProgram, TmState } from '../../src/types'
import { SUM_FRAMES, SYMBOLIC_SUM, symbolicFrame, symbolicProgram, tapeNamesOf, tmStateOf } from './tm-machines'

const NAMES = ['REG', 'WORK', 'STACK', 'HEAP', 'BOX']

const state = (over: Partial<TmState> = {}): TmState => tmStateOf(5, 3, 'abcde', over)

describe('tapeRows', () => {
  // `tapeRows`' ONE PIECE OF ARITHMETIC. `heads` and `window_start` are both MATERIALIZED-TAPE
  // coordinates (`viewmodel.rs`'s `TmState` struct doc), so the head's position inside the window
  // is their difference. Getting it wrong draws the marker on the wrong cell, silently.
  it('places the head at heads[i] - window_start[i]', () => {
    const [row] = tapeRows(state(), NAMES)
    expect(row?.headIndex).toBe(2)
    expect(row?.cells[row.headIndex]).toBe('c')
    expect(row?.headInWindow).toBe(true)
  })

  // A TAPE'S WINDOW ARRIVES AS ONE STRING, A CELL A CHARACTER, AND A CHARACTER IS NOT A UTF-16 UNIT. `𝟙` is one
  // symbol of a hand-written machine and two units of the string: indexed by unit, the window would have one cell too
  // many and the head would read half of it.
  it('takes a tape’s cells by character, so a symbol outside the basic plane is one cell', () => {
    const [row] = tapeRows(state({ heads: [4], window_start: [3], window: ['a𝟙c'] }), NAMES)
    expect(row?.cells).toEqual(['a', '𝟙', 'c'])
    expect(row?.cells[row.headIndex]).toBe('𝟙')
    expect(row?.headInWindow).toBe(true)
    const [past] = tapeRows(state({ heads: [6], window_start: [3], window: ['a𝟙c'] }), NAMES)
    expect(past?.headInWindow, 'three cells, so a head three past the start is outside').toBe(false)
  })

  it('places the head at 0 when the window starts at the head', () => {
    const [row] = tapeRows(state({ heads: [0], window_start: [0] }), NAMES)
    expect(row?.headIndex).toBe(0)
    expect(row?.headInWindow).toBe(true)
  })

  it('reports a head outside the window rather than clamping it', () => {
    // Not expected from `Tape::window`, which centres on the head — but a clamp would HIDE a
    // coordinate bug, and the pane can simply draw no marker.
    const [row] = tapeRows(state({ heads: [99], window_start: [3] }), NAMES)
    expect(row?.headIndex).toBe(96)
    expect(row?.headInWindow).toBe(false)
  })

  it('reports a head before the window as a negative index, not a clamped one', () => {
    const [row] = tapeRows(state({ heads: [1], window_start: [3] }), NAMES)
    expect(row?.headIndex).toBe(-2)
    expect(row?.headInWindow).toBe(false)
  })

  it('labels each tape from the names it was given', () => {
    const s = state({
      heads: [0, 0, 0, 0, 0],
      window_start: [0, 0, 0, 0, 0],
      window: ['a', 'b', 'c', 'd', 'e'],
    })
    expect(tapeRows(s, NAMES).map((r) => r.label)).toEqual(NAMES)
  })

  // `tapeNames()` describes machines THIS compiler produced. A hand-written machine may declare up to
  // MAX_TAPES, and a positional label is the honest answer past the array's end.
  it('falls back to a positional label past the end of the names', () => {
    const s = state({ heads: [0, 0], window_start: [0, 0], window: ['a', 'b'] })
    expect(tapeRows(s, ['ONLY']).map((r) => r.label)).toEqual(['ONLY', 'tape 1'])
  })

  it('returns one row per tape in the window, and no rows for none', () => {
    expect(tapeRows(state({ heads: [], window_start: [], window: [] }), NAMES)).toEqual([])
  })
})

describe('tapeLabel', () => {
  it("says the tape, the head's cell on the whole tape, and what it reads", () => {
    // The head is at cell 5 of the tape and index 2 of the window: the label says 5, and reads the window's 2.
    const [row] = tapeRows(state(), NAMES)
    expect(row === undefined ? '' : tapeLabel(row)).toBe('tape REG, head at cell 5, reading c')
  })

  it('says the blank symbol as a word', () => {
    const [row] = tapeRows(state({ window: ['ab_de'] }), NAMES)
    expect(row === undefined ? '' : tapeLabel(row)).toBe('tape REG, head at cell 5, reading blank')
  })

  it('says a head outside the window rather than reading a cell it is not on', () => {
    const [row] = tapeRows(state({ heads: [99], window_start: [3] }), NAMES)
    expect(row === undefined ? '' : tapeLabel(row)).toBe('tape REG, head at cell 99, outside the window')
  })

  it('names an unnamed tape once, not twice', () => {
    const [row] = tapeRows(state(), [])
    expect(row === undefined ? '' : tapeLabel(row)).toBe('tape 0, head at cell 5, reading c')
  })
})

describe('resultField', () => {
  /** A one-tape frame whose REG window is `window` from cell `start`, its head home on cell 0. */
  const reg = (window: string, start = 0): TmState => tmStateOf(0, start, window)

  it('finds REG field 0 on screen', () => {
    expect(resultField(reg('#1111#1010#____')), 'sum_to(5) under binary').toEqual({ from: 1, to: 5 })
    expect(resultField(reg('#00000000001111110011000100111000#0000')), 'fact(12) under binary').toEqual({
      from: 1,
      to: 33,
    })
    expect(resultField(reg(`#${'1'.repeat(40)}`)), 'a unary field that runs past the window').toEqual({
      from: 1,
      to: 41,
    })
    expect(resultField(reg('#1111#1010#', 3)), 'a window from cell 3').toBeNull()
    expect(resultField(reg('1111#1010#')), 'a first cell that is not #').toBeNull()
  })
})

describe('resultRuns', () => {
  /** A five-tape frame whose HEAP window is `window` from cell `start`, with `result`'s runs. */
  const heap = (window: string, start: number, result: TmState['result']): TmState => ({
    ...tmStateOf(0, 0, '#'),
    heads: [0, 0, 0, start, 0],
    window_start: [0, 0, 0, start, 0],
    window: ['#', '', '', window, ''],
    result,
  })

  it('cuts each run to the window and leaves out those wholly off it', () => {
    const window = '@1#@11#@1111111#1@11#111_'
    expect(
      resultRuns(
        heap(window, 0, [
          { from: 1, to: 8 },
          { from: 18, to: 25 },
        ]),
        3,
      ),
    ).toEqual([
      { from: 1, to: 8 },
      { from: 18, to: 25 },
    ])
    expect(
      resultRuns(
        heap(window, 10, [
          { from: 1, to: 8 },
          { from: 18, to: 40 },
        ]),
        3,
      ),
      'from cell 10',
    ).toEqual([{ from: 8, to: 25 }])
    expect(resultRuns(heap('@𝟙#', 0, [{ from: 0, to: 9 }]), 3), 'cut at the third character').toEqual([
      { from: 0, to: 3 },
    ])
    expect(resultRuns(heap(window, 0, null), 3), 'no result').toEqual([])
    expect(resultRuns(heap(window, 0, [{ from: 1, to: 8 }]), -1), 'no tape named HEAP').toEqual([])
  })
})

/** The row of `program`'s tape `name` in `state`. */
const rowOf = (program: TmProgram, state: TmState, name: string) =>
  tapeRows(state, tapeNamesOf(program), program).find((r) => r.label === name)

/** The names of the `regs` row's cells that `marked` picks. */
const named = (cells: ReturnType<typeof regCells>, marked: 'written' | 'result') =>
  cells.filter((c) => c[marked]).map((c) => c.name)

describe('a symbolic machine’s tapes', () => {
  it('splits a symbolic window at its spaces', () => {
    const row = rowOf(SYMBOLIC_SUM, symbolicFrame(SYMBOLIC_SUM, 0, { stack: ['12 -3 _ #', 4, 5] }), 'stack')
    expect(row?.cells).toEqual(['12', '-3', '_', '#'])
    expect(row?.headIndex, 'the head on the second').toBe(1)
    expect(rowOf(SYMBOLIC_SUM, symbolicFrame(SYMBOLIC_SUM, 0, { stack: '' }), 'stack')?.cells, 'no cells').toEqual([])
  })

  it('leaves the one-cell tapes to the regs row, and each row knows its tape', () => {
    const rows = tapeRows(SUM_FRAMES[0] as TmState, tapeNamesOf(SYMBOLIC_SUM), SYMBOLIC_SUM)
    expect(rows.map((r) => [r.tape, r.label])).toEqual([
      [5, 'work'],
      [6, 'stack'],
      [7, 'heap'],
      [8, 'box'],
    ])
    const cells = regCells(SUM_FRAMES[2] as TmState, SYMBOLIC_SUM, null, false)
    expect(cells.map((c) => [c.tape, c.name, c.value])).toEqual([
      [0, 'rr', '0'],
      [3, 'pairs', '0'],
      [4, 'boxes', '0'],
      [1, 'r0', '1'],
      [2, 'r1', '2'],
    ])
  })

  it('puts the counts first where rr is on the shared tape, which keeps its order', () => {
    const program = symbolicProgram(['r0', 'r1'], [], ['r2', 'rr'])
    const state = symbolicFrame(program, 0)
    expect(regCells(state, program, null, false).map((c) => [c.tape, c.name])).toEqual([
      [3, 'pairs'],
      [4, 'boxes'],
      [0, 'r0'],
      [1, 'r1'],
    ])
    expect(rowOf(program, state, 'shared')?.registers).toEqual(['r2', 'rr'])
  })

  it('reads what a step wrote off the frame before it', () => {
    const [, , pc2, , halt] = SUM_FRAMES as TmState[]
    expect([pc2?.state, pc2?.rule], 'precondition: in pc2, about to fire its first rule').toEqual([2, 0])
    expect(writtenTapes(SYMBOLIC_SUM, pc2 ?? null)).toEqual(new Set([0]))
    expect(writtenTapes(SYMBOLIC_SUM, null), 'no frame before').toEqual(new Set())
    expect(writtenTapes(SYMBOLIC_SUM, halt ?? null), 'no rule to fire').toEqual(new Set())
  })

  it('outlines both registers of a step that writes two', () => {
    const cons = symbolicProgram(['rr', 'r0'], [['heap', 'pairs', 'rr']])
    const cells = regCells(symbolicFrame(cons, 1, { rr: '1', pairs: '1' }), cons, symbolicFrame(cons, 0), false)
    expect(named(cells, 'written')).toEqual(['rr', 'pairs'])
  })

  it('has a cell for every register of a shared tape, empty where its window does not reach', () => {
    const shared = ['r1', 'r2', 'r3', 'r4', 'r5', 'a0']
    const program = symbolicProgram(['rr', 'r0'], [], shared)
    const row = rowOf(program, symbolicFrame(program, 0, { shared: ['7 8', 3, 4] }), 'shared')
    expect(row?.registers).toEqual(shared)
    expect(row?.cells).toEqual(['', '', '', '7', '8', ''])
    expect({ at: row?.headIndex, in: row?.headInWindow }, 'the head, on r5').toEqual({ at: 4, in: true })
    const past = rowOf(program, symbolicFrame(program, 0, { shared: ['7 8', 3, 1] }), 'shared')
    expect(past?.headInWindow, 'a head the window does not reach').toBe(false)
    expect(rowOf(program, symbolicFrame(program, 0), 'work')?.registers, 'no names on another tape').toBeNull()
  })

  it('marks rr on its own tape, in the regs row', () => {
    const halt = SUM_FRAMES[4] as TmState
    expect(named(regCells(halt, SYMBOLIC_SUM, null, true), 'result')).toEqual(['rr'])
    expect(named(regCells(halt, SYMBOLIC_SUM, null, false), 'result'), 'before the result').toEqual([])
    expect(resultField(halt, SYMBOLIC_SUM), 'on no other row').toBeNull()
  })

  it('marks rr on the shared tape when that is where it lives', () => {
    const program = symbolicProgram(['r0'], [], ['r1', 'rr', 'r2'])
    const at = (start: number) => symbolicFrame(program, 0, { shared: ['10 20', start, start] })
    expect(resultTape(program)).toBe(1)
    expect(resultField(at(0), program), 'in a window from cell 0').toEqual({ from: 1, to: 2 })
    expect(resultField(at(1), program), 'in a window from cell 1').toEqual({ from: 1, to: 2 })
    expect(resultField(at(2), program), 'left of the window').toBeNull()
    expect(named(regCells(at(0), program, null, true), 'result'), 'and nothing in the regs row').toEqual([])
  })

  it('cuts a list result’s runs to a symbolic HEAP’s cells, not its characters', () => {
    const state = symbolicFrame(SYMBOLIC_SUM, 4, { heap: '52 0 41' }, { result: [{ from: 0, to: 6 }] })
    expect(resultRuns(state, 7, SYMBOLIC_SUM)).toEqual([{ from: 0, to: 3 }])
  })

  it('says a regs row to a screen reader', () => {
    const [, , pc2, pc3, halt] = SUM_FRAMES as TmState[]
    const said = (state: TmState | undefined, before: TmState | undefined) =>
      regsLabel(regCells(state as TmState, SYMBOLIC_SUM, before ?? null, false), before !== undefined)
    expect(said(pc3, pc2)).toBe('registers, 5 cells; this step wrote rr: 3')
    expect(said(halt, pc3)).toBe('registers, 5 cells; this step wrote none of them')
    const cons = symbolicProgram(['rr', 'r0'], [['r0', 'pairs']])
    const [before, after] = [symbolicFrame(cons, 0), symbolicFrame(cons, 1, { r0: '1', pairs: '2' })]
    expect(regsLabel(regCells(after, cons, before, false), true), 'in the order the cells stand in').toBe(
      'registers, 4 cells; this step wrote pairs: 2, r0: 1',
    )
    expect(said(pc3, undefined), 'with no frame before to say what the step wrote').toBe('registers, 5 cells')
  })

  it('says which register a shared tape’s head is on', () => {
    const program = symbolicProgram(['rr', 'r0'], [], ['r1', 'r2', 'r3', 'r4', 'r5'])
    const said = (head: number) => {
      const row = rowOf(program, symbolicFrame(program, 0, { shared: ['22 333 _', 1, head] }), 'shared')
      return row === undefined ? '' : tapeLabel(row)
    }
    expect(said(2)).toBe('tape shared, head at r3, reading 333')
    expect(said(3)).toBe('tape shared, head at r4, reading blank')
    expect(said(4), 'a head no cell of the window is under').toBe('tape shared, head at r5, outside the window')
  })
})
