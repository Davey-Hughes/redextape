import { type LegKey, legOfKey } from './flag-keys'
import { counted, n } from './format'
import { LEG_NAME, LEGS } from './legs'
import {
  ASM_ABSENT,
  CLIF_ABSENT,
  type LambdaLeg,
  type Leg,
  type LegResult,
  type ResultLegs,
  type RxmLeg,
  type TmLeg,
} from './protocol'
import type { Diagnostic, RunStatus, RxmCap } from './types'
import { decodedText } from './types'

export type Row = { leg: string; label: string; value: string; note?: string }

/**
 * How a λ run's end reads.
 *
 * `Running` PRODUCES A ROW. The worker posts `result` once every leg's first fill is over, while a λ run may still be
 * going, and `lambdaStatus().run` is `Running` then. `lambdaRows` below must not call that term a normal form, and
 * this must say that the run goes on rather than staying silent about it.
 *
 * `Capped` AND `DepthRefused` ARE WORDED DIFFERENTLY ON PURPOSE. Raising the cap helps the first and
 * provably cannot help the second, so the wording carries the distinction `RunStatus` has separate
 * variants for.
 */
function runNote(run: RunStatus | null): string | null {
  switch (run) {
    case 'Running':
      return 'still reducing'
    case 'Capped':
      return 'stopped at the step cap'
    case 'DepthRefused':
      return 'the term is deeper than the reducer allows'
    default:
      return null
  }
}

function lambdaRows(l: LambdaLeg): Row[] {
  if (!l.status.available) return [{ leg: 'λ', label: 'declined', value: l.status.reason }]

  const rows: Row[] = []
  if (l.state) {
    // ONLY `Ended` EARNS THE NAME "normal form". `Running` here means the result came while the term was still
    // reducing — labelling it a normal form next to "value: not finished" would say two contradictory things with
    // nothing explaining the gap between them.
    const label = l.status.run === 'Ended' ? 'normal form' : 'term so far'
    const row: Row = { leg: 'λ', label, value: l.state.text }
    // The text is SHOWN as well as marked. A BYTE cut is a prefix of the real term, so showing it is
    // honest. A DEPTH cut is not — `parens` closes every open paren as the stack unwinds, so the text
    // can be well-formed λ that reparses into a DIFFERENT, shorter term — which is why the two say
    // different things rather than sharing one word.
    if (l.state.cut === 'Bytes') row.note = '… truncated at 64 KiB'
    if (l.state.cut === 'Depth') row.note = '… too deep to show in full'
    rows.push(row)
    rows.push({ leg: 'λ', label: 'steps', value: counted(l.state.step, 'reduction') })
  }
  const note = runNote(l.status.run)
  if (note) rows.push({ leg: 'λ', label: 'run', value: note })
  if (l.value) rows.push({ leg: 'λ', label: 'value', value: decodedText(l.value) })
  return rows
}

function tmRows(t: TmLeg): Row[] {
  if (!t.status.available) return [{ leg: 'TM', label: 'declined', value: t.status.reason }]

  const rows: Row[] = []
  if (t.status.width !== null) rows.push({ leg: 'TM', label: 'width', value: `${n(t.status.width)} cells` })

  if (t.status.total_steps !== null) {
    // `total_steps` IS A LENGTH ONLY WHEN A FINAL CONFIGURATION EXISTS, AND `run` DOES NOT SAY WHETHER
    // ONE DOES — it reports where the CURSOR stands, and nothing here steps the cursor, so it reads
    // "Running" for a run `ensureTm` already finished. `tmValueFor` is the signal: `Unfinished` means no
    // halted run was recorded and the cursor has not halted either.
    //
    // AND THE CAPPED WORDING DOES NOT NAME THE CAP. `TmCursor` caps on the step budget and on the
    // live-cell budget; `trace.rs` records that no test can tell those two apart, and under the cell
    // cap this count lands well below the step budget. "The 2,870-step cap" would be a guess.
    const finished = t.value !== null && t.value !== 'Unfinished'
    rows.push({
      leg: 'TM',
      label: 'steps',
      value: finished
        ? counted(t.status.total_steps, 'transition')
        : `stopped after ${counted(t.status.total_steps, 'transition')} at a cap`,
    })
  }

  if (t.value) rows.push({ leg: 'TM', label: 'value', value: decodedText(t.value) })
  return rows
}

/** A full cap in words: what the machine ran out of. The step cap is not here — raising it resumes the run. */
const FULL: Readonly<Record<Exclude<RxmCap, 'Steps'>, string>> = {
  Stack: 'the call stack is full',
  Heap: 'the heap is full',
  Mem: 'its saved call frames are full',
}

/**
 * A machine leg's rows (Plan 7 part 5 spec §5.5), under `leg`, the name the readout groups each leg's rows by: its
 * steps as instructions, and its value. The rxm leg's and the CLIF leg's, which count the same instructions to the same
 * ends, but for the rxm leg's fault, which it counts as one step more (`session.rs`'s `RxmLeg::step`).
 *
 * **`total_steps` IS THE RUN'S END WHEN ONE EXISTS**, `ensureRxmFor`'s, the CLIF stepper's or a continued cursor's, so
 * it is a length once a run finished and how far the run has gone otherwise — `tmRows`' distinction, read the same way,
 * off whether the value is `Unfinished`. A fault is an end: it has a length, and its value says what faulted where.
 *
 * **A RUN STILL GOING COUNTS SO FAR ONLY PAST `compiled`**, where compile's own run stopped: up to it the count is
 * that run's end at a cap, read as the TM row's, and the cap is named once the recording has reached it.
 */
function machineRows(leg: string, a: RxmLeg, compiled: number | null): Row[] {
  if (!a.status.available) return [{ leg, label: 'declined', value: a.status.reason }]
  const rows: Row[] = []
  if (a.status.total_steps !== null) {
    const steps = counted(a.status.total_steps, 'instruction')
    const finished = a.value !== null && a.value !== 'Unfinished'
    const cap = a.status.run === 'Capped' ? a.status.cap : null
    rows.push({
      leg,
      label: 'steps',
      value: finished
        ? steps
        : a.status.run === 'Running' && (compiled === null || a.status.total_steps > compiled)
          ? `${steps} so far`
          : cap === null || cap === 'Steps'
            ? `stopped after ${steps} at a cap`
            : `stopped after ${steps} — ${FULL[cap]}`,
    })
  }
  if (a.value) rows.push({ leg, label: 'value', value: decodedText(a.value) })
  return rows
}

/** The rxm leg's rows, `compiled` the total compile's run of it stopped at (`LegState.total`). */
function rxmRows(a: RxmLeg, compiled: number | null): Row[] {
  return machineRows(LEG_NAME.rxm, a, compiled)
}

function optionalMachineRows(leg: string, a: RxmLeg): Row[] {
  return a.status.available ? machineRows(leg, a, null) : []
}

/**
 * The CLIF leg's rows: the rxm leg's, under CLIF's name. **NONE WHILE NO CLIF STEPPER IS BUILT** (`CLIF_ABSENT`), not a
 * *declined* row: a leg not built has not been refused, and a CLIF build that fails says why in the CLIF view, which is
 * the one place a reader asked for it.
 */
export function clifResultRows(a: RxmLeg): Row[] {
  return optionalMachineRows(LEG_NAME.clif, a)
}

/** The asm leg's rows when an executable run exists (`ASM_ABSENT` omits rows on arm64/declined/error). */
export function asmResultRows(a: RxmLeg): Row[] {
  return optionalMachineRows(LEG_NAME.asm, a)
}

const ROWS: { readonly [K in Leg]: (part: LegResult[K], rxmCompiled: number | null) => Row[] } = {
  lambda: lambdaRows,
  rxm: rxmRows,
  tm: tmRows,
  clif: clifResultRows,
  asm: asmResultRows,
}

const ABSENT: { readonly [K in 'clif' | 'asm']: RxmLeg } = { clif: CLIF_ABSENT, asm: ASM_ABSENT }

/**
 * `kind`'s part of a stored result, or the absent one. **BY KIND, NOT BY THE LEG'S KEY**: a listing chosen gives the leg
 * its key with its first frames, and until its `result` comes the stored one names the key before.
 */
export function partOf(legs: ResultLegs, kind: 'clif' | 'asm'): RxmLeg {
  const key = Object.keys(legs).find((k) => legOfKey(k) === kind)
  return key === undefined ? ABSENT[kind] : (legs[key] as RxmLeg)
}

/** `legs` with `kind`'s part absent, found as `partOf` finds it. */
export function withoutPart(legs: ResultLegs, kind: 'clif' | 'asm'): ResultLegs {
  const absent = Object.keys(legs).filter((key) => legOfKey(key) === kind)
  return { ...legs, ...Object.fromEntries(absent.map((key) => [key, ABSENT[kind]])) }
}

/** Keys of `legs`, ordered by `LEGS` with insertion order preserved within each leg kind. */
export function orderedResultKeys(legs: ResultLegs): LegKey[] {
  return Object.keys(legs)
    .map((key, index) => ({ key, index, rank: LEGS.indexOf(legOfKey(key)) }))
    .sort((a, b) => a.rank - b.rank || a.index - b.index)
    .map((entry) => entry.key)
}

/** Every leg key's rows, in `LEGS`' order (insertion order within a leg), `rxmCompiled` the total compile's rxm run stopped at. */
export function resultRows(legs: ResultLegs, rxmCompiled: number | null = null): Row[] {
  return orderedResultKeys(legs).flatMap((key) => {
    const part = legs[key]
    if (part === undefined) return []
    return (ROWS[legOfKey(key)] as (part: LegResult[Leg], rxmCompiled: number | null) => Row[])(part, rxmCompiled)
  })
}

/**
 * ONLY ERROR-SEVERITY DIAGNOSTICS ARE COUNTED. `analyze` returns warnings too, and only an error
 * withholds the session — counting the whole array would report a number the user cannot reconcile
 * with the markers in the gutter.
 */
export function noSessionRows(diagnostics: Diagnostic[]): Row[] {
  const errors = diagnostics.filter((d) => d.severity === 'Error').length
  return [{ leg: '', label: '', value: `not compiled — ${n(errors)} ${errors === 1 ? 'error' : 'errors'}` }]
}
