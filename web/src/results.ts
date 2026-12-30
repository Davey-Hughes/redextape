import { type LegKey, legOfKey } from './flag-keys'
import { counted, n } from './format'
import { isStepperLeg } from './legs'
import type { LambdaLeg, Leg, LegResult, ResultLegs, RxmLeg, TmLeg } from './protocol'
import type { ProgramResult } from './readout'
import type { Diagnostic, RunStatus, RxmCap } from './types'
import { decodedText } from './types'

/** One fact of a run, whose own name the readout puts before `label` (`readout.ts`). */
export type Row = { label: string; value: string; note?: string }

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
  if (!l.status.available) return [{ label: 'declined', value: l.status.reason }]

  const rows: Row[] = []
  if (l.state) {
    // ONLY `Ended` EARNS THE NAME "normal form". `Running` here means the result came while the term was still
    // reducing — labelling it a normal form next to "value: not finished" would say two contradictory things with
    // nothing explaining the gap between them.
    const label = l.status.run === 'Ended' ? 'normal form' : 'term so far'
    const row: Row = { label, value: l.state.text }
    // The text is SHOWN as well as marked. A BYTE cut is a prefix of the real term, so showing it is
    // honest. A DEPTH cut is not — `parens` closes every open paren as the stack unwinds, so the text
    // can be well-formed λ that reparses into a DIFFERENT, shorter term — which is why the two say
    // different things rather than sharing one word.
    if (l.state.cut === 'Bytes') row.note = '… truncated at 64 KiB'
    if (l.state.cut === 'Depth') row.note = '… too deep to show in full'
    rows.push(row)
    rows.push({ label: 'steps', value: counted(l.state.step, 'reduction') })
  }
  const note = runNote(l.status.run)
  if (note) rows.push({ label: 'run', value: note })
  if (l.value) rows.push({ label: 'value', value: decodedText(l.value) })
  return rows
}

function tmRows(t: TmLeg): Row[] {
  if (!t.status.available) return [{ label: 'declined', value: t.status.reason }]

  const rows: Row[] = []
  if (t.status.width !== null) rows.push({ label: 'width', value: `${n(t.status.width)} cells` })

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
      label: 'steps',
      value: finished
        ? counted(t.status.total_steps, 'transition')
        : `stopped after ${counted(t.status.total_steps, 'transition')} at a cap`,
    })
  }

  if (t.value) rows.push({ label: 'value', value: decodedText(t.value) })
  return rows
}

/** A full cap in words: what the machine ran out of. The step cap is not here — raising it resumes the run. */
const FULL: Readonly<Record<Exclude<RxmCap, 'Steps'>, string>> = {
  Stack: 'the call stack is full',
  Heap: 'the heap is full',
  Mem: 'its saved call frames are full',
}

/**
 * A machine leg's rows (Plan 7 part 5 spec §5.5): its steps as instructions, and its value. The rxm leg's and the CLIF
 * leg's, which count the same instructions to the same ends, but for the rxm leg's fault, which it counts as one step
 * more (`session.rs`'s `RxmLeg::step`).
 *
 * **`total_steps` IS THE RUN'S END WHEN ONE EXISTS**, `ensureRxmFor`'s, the CLIF stepper's or a continued cursor's, so
 * it is a length once a run finished and how far the run has gone otherwise — `tmRows`' distinction, read the same way,
 * off whether the value is `Unfinished`. A fault is an end: it has a length, and its value says what faulted where.
 *
 * **A RUN STILL GOING COUNTS SO FAR ONLY PAST `compiled`**, where compile's own run stopped (`LegState.total`): up to
 * it the count is that run's end at a cap, as in the TM's row, and the cap is named once the recording has reached it.
 */
function machineRows(a: RxmLeg, compiled: number | null): Row[] {
  if (!a.status.available) return [{ label: 'declined', value: a.status.reason }]
  const rows: Row[] = []
  if (a.status.total_steps !== null) {
    const steps = counted(a.status.total_steps, 'instruction')
    const finished = a.value !== null && a.value !== 'Unfinished'
    const cap = a.status.run === 'Capped' ? a.status.cap : null
    rows.push({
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
  if (a.value) rows.push({ label: 'value', value: decodedText(a.value) })
  return rows
}

/**
 * A stepper leg's rows, as the rxm leg's. **NONE WHILE IT HAS NO STEPPER** (`protocol.ts`'s `STEPPER_ABSENT`), not a
 * *declined* row: a leg not built, or built for arm64, has not been refused, and one whose build fails says why in its
 * view, which is the one place a reader asked for it.
 */
function stepperRows(a: RxmLeg): Row[] {
  return a.status.available ? machineRows(a, null) : []
}

const ROWS: { readonly [K in Leg]: (part: LegResult[K], rxmCompiled: number | null) => Row[] } = {
  lambda: lambdaRows,
  rxm: machineRows,
  tm: tmRows,
  clif: stepperRows,
  asm: stepperRows,
  llvm: stepperRows,
}

/**
 * What the stored result `r` says of `key`'s run. **OF THAT RUN ALONE**: a run chosen is asked for beside the one its
 * view shows, which has the view until the new one is ready, so `r` can name both, or only the one before.
 */
export function partOf(r: ProgramResult | null, key: LegKey): LegResult[Leg] | undefined {
  return r?.kind === 'result' ? r.legs[key] : undefined
}

/** Whether `r` says something of `key`'s run, by what is `held` of it or its own part: a stepper leg's once counted. */
export function isCounted(r: ProgramResult | null, key: LegKey): boolean {
  const part = (r?.kind === 'result' ? r.held?.[key] : undefined) ?? partOf(r, key)
  if (part === undefined) return false
  return !isStepperLeg(legOfKey(key)) || part.status.available
}

/** `r` with no part for `key`'s run: its stepper is gone, and the readout has rows for a run only while it has one. */
export function withoutPart(r: ProgramResult, key: LegKey): ProgramResult {
  if (partOf(r, key) === undefined || r.kind !== 'result') return r
  const { [key]: _, ...legs } = r.legs
  return { ...r, legs }
}

/** The rows of `key`'s run; `rxmCompiled` is where compile's run of each rxm leg stopped. */
export function legRows(
  legs: ResultLegs,
  key: LegKey,
  rxmCompiled: Readonly<Record<LegKey, number | null>> = {},
): Row[] {
  const part = legs[key]
  if (part === undefined) return []
  const rows = ROWS[legOfKey(key)] as (part: LegResult[Leg], rxmCompiled: number | null) => Row[]
  return rows(part, rxmCompiled[key] ?? null)
}

/**
 * ONLY ERROR-SEVERITY DIAGNOSTICS ARE COUNTED. `analyze` returns warnings too, and only an error
 * withholds the session — counting the whole array would report a number the user cannot reconcile
 * with the markers in the gutter.
 */
export function noSessionRows(diagnostics: Diagnostic[]): Row[] {
  const errors = diagnostics.filter((d) => d.severity === 'Error').length
  return [{ label: '', value: `not compiled — ${n(errors)} ${errors === 1 ? 'error' : 'errors'}` }]
}
