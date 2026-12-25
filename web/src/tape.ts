import type { SymbolicTape, TmProgram, TmState } from './types'

export type TapeRow = {
  /** The tape's number, which is not the row's place where a symbolic machine's registers have no row here. */
  tape: number
  label: string
  /** The cells the frame sends; of a shared tape, one for each of `registers`, empty where the frame does not send it. */
  cells: string[]
  /** The register each of `cells` holds, on a symbolic machine's shared tape; `null` on any other. */
  registers: readonly string[] | null
  /** The head's index INTO `cells`. May fall outside `cells` — see `headInWindow`. */
  headIndex: number
  headInWindow: boolean
  /** The head's cell on the whole tape — `heads[i]`, a materialized-tape coordinate. */
  head: number
  /** Whether `label` is the tape's own name, or the `tape i` stand-in for a tape the header did not name. */
  named: boolean
}

/** A cell of the `regs` row: a symbolic machine's tape that only ever uses one, a register's or a count's. */
export type RegCell = {
  tape: number
  name: string
  /** Whether it is a count, not a register. */
  count: boolean
  value: string
  /** Whether the step into the frame wrote it. */
  written: boolean
  /** Whether it is the run's result. */
  result: boolean
}

/** The register a run leaves its answer in. */
export const RESULT = 'rr'

/**
 * A tape's window as its cells: a symbolic machine's at its spaces, and a character machine's **BY CHARACTER, NOT BY
 * UTF-16 UNIT**, since a symbol outside the basic plane is one cell and two units. Done once a frame drawn, not once a
 * frame recorded, which is why the string is what crosses from the worker.
 */
function cellsOf(window: string | undefined, program: TmProgram | undefined): string[] {
  const text = window ?? ''
  if ((program?.symbolic ?? null) === null) return Array.from(text)
  return text === '' ? [] : text.split(' ')
}

/** Whether a tape is a cell of the `regs` row, and so no row of its own. */
const inRegs = (tape: SymbolicTape | undefined): boolean => tape?.kind === 'register' || tape?.kind === 'count'

/**
 * A `TmState`'s windows as labelled rows, but those `regCells` takes, with the head located in each.
 *
 * `headIndex = heads[i] - window_start[i]` IS THE WHOLE JOB, and it is here so it can be tested without a DOM. Both
 * are materialized-tape coordinates (`viewmodel.rs`'s `TmState` struct doc), and treating either as window-relative
 * puts the marker on the wrong cell with nothing to notice it. **A SHARED TAPE'S ROW STARTS AT THE TAPE'S FIRST CELL,
 * WHEREVER ITS WINDOW DOES**, so that each register keeps its place as the head moves the window.
 *
 * AN OUT-OF-WINDOW HEAD IS REPORTED, NOT CLAMPED. `Tape::window` centres on the head so it should not happen, and a
 * clamp would turn a coordinate bug into a marker that is merely in the wrong place, which is worse than a visible gap.
 */
export function tapeRows(state: TmState, names: readonly string[], program?: TmProgram): TapeRow[] {
  return state.window.flatMap((window, tape) => {
    const symbolic = program?.symbolic?.[tape]
    if (inRegs(symbolic)) return []
    const sent = cellsOf(window, program)
    const start = state.window_start[tape] ?? 0
    const head = state.heads[tape] ?? 0
    const registers = symbolic?.kind === 'shared' ? symbolic.registers : null
    return [
      {
        tape,
        label: names[tape] ?? `tape ${tape}`,
        cells: registers?.map((_, i) => sent[i - start] ?? '') ?? sent,
        registers,
        headIndex: registers === null ? head - start : head,
        headInWindow: head >= start && head < start + sent.length,
        head,
        named: names[tape] !== undefined,
      },
    ]
  })
}

/** The tapes the step into a frame wrote, by the rule `before` was about to fire. None for a character machine. */
export function writtenTapes(program: TmProgram, before: TmState | null): ReadonlySet<number> {
  const rule = before === null || before.rule === null ? undefined : program.states[before.state]?.rules[before.rule]
  return new Set(rule !== undefined && 'writes' in rule ? rule.writes : [])
}

/** The `regs` row's cells: `rr`, the counts, then the other registers, in tape order. Empty for a character machine. */
export function regCells(state: TmState, program: TmProgram, before: TmState | null, result: boolean): RegCell[] {
  const written = writtenTapes(program, before)
  const cells = (program.symbolic ?? []).flatMap((symbolic, tape) => {
    if (!inRegs(symbolic)) return []
    const { name, kind } = symbolic
    const value = state.window[tape] ?? ''
    return [
      { tape, name, count: kind === 'count', value, written: written.has(tape), result: result && name === RESULT },
    ]
  })
  const place = ({ name, count }: RegCell) => (name === RESULT ? 0 : count ? 1 : 2)
  return cells.sort((a, b) => place(a) - place(b))
}

/** The tape a run's result is on: a character machine's REG, and a symbolic machine's `rr` or the one it shares. */
export function resultTape(program?: TmProgram): number {
  return program?.symbolic?.findIndex((t) => t.name === RESULT || t.registers.includes(RESULT)) ?? 0
}

/**
 * The run's result on its tape's row, `resultTape`'s, as indices into `tapeRows`' cells, `to` exclusive. A character
 * machine's is REG's field 0: from the cell after the `#` that opens the tape to the next `#` or the window's end, so
 * a field wider than the window is the part of it on screen. A symbolic machine's is `rr`'s cell on a shared tape, where
 * the window reaches it; `null` where `rr` has a tape to itself, which `regCells` marks.
 *
 * **REG'S IS `null` UNLESS ITS WINDOW STARTS AT THE TAPE'S CELL 0 AND THAT CELL IS THE `#`.** The encoding's gadgets
 * enter and leave with REG's head on that leading `#`, its home, so a run that halts there has REG's window from cell
 * 0; from anywhere else the first `#` in the window would open some later field.
 */
export function resultField(
  state: TmState,
  program?: TmProgram,
): { readonly from: number; readonly to: number } | null {
  const tape = resultTape(program)
  const cells = cellsOf(state.window[tape], program)
  const symbolic = program?.symbolic ?? null
  if (symbolic !== null) {
    const at = symbolic[tape]?.registers.indexOf(RESULT) ?? -1
    const start = state.window_start[tape] ?? 0
    return at >= start && at < start + cells.length ? { from: at, to: at + 1 } : null
  }
  if (state.window_start[tape] !== 0 || cells[0] !== '#') return null
  const end = cells.indexOf('#', 1)
  return { from: 1, to: end === -1 ? cells.length : end }
}

/**
 * The cells of a list result on HEAP, the tape `heap` numbers: `TmState.result`'s runs as indices into `tapeRows`'
 * cells, `to` exclusive, each cut to the window and those wholly off it left out, since what the window shows is what
 * is marked. Empty for a frame with no result, and for a `heap` no tape has.
 */
export function resultRuns(
  state: TmState,
  heap: number,
  program?: TmProgram,
): { readonly from: number; readonly to: number }[] {
  const start = state.window_start[heap] ?? 0
  const len = cellsOf(state.window[heap], program).length
  return (state.result ?? []).flatMap((run) => {
    const from = Math.max(run.from - start, 0)
    const to = Math.min(run.to - start, len)
    return from < to ? [{ from, to }] : []
  })
}

/** A cell's symbol as a screen reader is given it: the blank is `blank`, since `_` is a glyph and not a word. */
const spoken = (symbol: string): string => (symbol === '_' ? 'blank' : symbol)

/**
 * What a tape row says to a screen reader, where a sighted reader sees a bordered cell — accessibility item 4
 * (spec §9.3): `tape reg, head at cell 12, reading 1`, or `tape shared, head at r3, reading 333`.
 *
 * **SAID ON DEMAND, NOT ANNOUNCED.** It is the row's label, read when a reader moves to the row; no live region
 * repeats it per step, since at 5,000 steps a second that would be noise (spec §9.3).
 *
 * A HEAD OUTSIDE THE WINDOW IS SAID, NOT GUESSED AT, for `tapeRows`' reason: the pane draws no marker for it.
 */
export function tapeLabel(row: TapeRow): string {
  const read = row.headInWindow ? row.cells[row.headIndex] : undefined
  const reading = read === undefined ? 'outside the window' : `reading ${spoken(read)}`
  const at = row.registers?.[row.headIndex] ?? `cell ${row.head}`
  return `${row.named ? `tape ${row.label}` : row.label}, head at ${at}, ${reading}`
}

/**
 * What the `regs` row says, as `tapeLabel` does: the values the step wrote, which the row's scroll can hide, where
 * `stepped` says there is a frame before to read them off.
 */
export function regsLabel(cells: readonly RegCell[], stepped: boolean): string {
  const row = `registers, ${cells.length} cells`
  if (!stepped) return row
  const wrote = cells.filter((c) => c.written).map((c) => `${c.name}: ${spoken(c.value)}`)
  return `${row}; this step wrote ${wrote.length === 0 ? 'none of them' : wrote.join(', ')}`
}
