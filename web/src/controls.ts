import { n } from './format'
import type { RecordEnd } from './protocol'

/** Everything the control strip needs to know about one leg, and nothing about the DOM. */
export type LegView = {
  available: boolean
  reason: string
  head: number
  length: number
  oldestStep: number
  currentStep: number
  newestStep: number
  evicted: boolean
  /** `null` while recording is still in flight. */
  done: RecordEnd | null
  /**
   * Whether this leg's session has claimed a generation the worker has not answered — the client's
   * `awaitingRun`. Every frontier operation is dropped by the worker while it is true, so the
   * controls that send one are withdrawn rather than left to fail in silence.
   */
  awaitingRun: boolean
  /** Whether this leg's play button is on — `LegState.playing`. */
  playing: boolean
  /** The step a shared link's position is taking this leg to, or `null` — `LegState.pending`. */
  pending: number | null
  /**
   * Whether a rewind emptied the ring and its first frames have not come (`sessions.ts`'s `legRewinding`): the leg is
   * recording from step 0, which `rewinding` and the step line say, rather than not run.
   */
  rewinding: boolean
  /** Whether `▶` pressed at the frontier owes the leg a step the next frame pays — `History.stepOwed`. */
  stepOwed: boolean
  /** Whether `⏭`'s run goes on, or waits to start for this view — `LegState.running` or `toEndAhead`. */
  running: boolean
  /**
   * The run's length as compile found it (`LegState.total`), or `null`; for a run compile's cap stopped, the step it
   * stopped at. TM and rxm have one, since compile runs their machines to an end or a cap. λ and clif have none:
   * compile builds the λ cursor without running it, and builds no clif cursor at all, the clif stepper being built after
   * its reply.
   */
  total: number | null
  /** Whether compile's run stopped at a cap at `total`, which a raised cap carries past (`LegState.totalCapped`). */
  totalCapped: boolean
}

export type ControlState = {
  canBack: boolean
  canForward: boolean
  /**
   * Whether `⏭` has something to do: a newer kept step to go to, its run to stop, or a run to start on a recording that
   * has not ended (hidden-recording spec §4.1), which the worker cannot take while a compile is awaited.
   */
  canToNewest: boolean
  canPlay: boolean
  canRestart: boolean
  /**
   * Whether the head is on the newest kept frame of a run still recording, so that a next step is to come: a `▶` off
   * under the focus waits for it rather than handing the focus on (`step-controls.ts`).
   */
  waiting: boolean
  /**
   * Whether `⏭`'s run goes on (`LegView.running`): `⏭` reads `stop here` and waits, its presses still taken, since
   * its next one is the stop (`step-controls.ts`). Not during a recompile, which ends the run in the worker.
   */
  running: boolean
  /**
   * Whether a rewind emptied the ring and its first frames are on their way (`LegView.rewinding`): a `↺` whose press
   * started it waits for them. Not `waiting`, which needs a newest frame the emptied ring does not have.
   */
  rewinding: boolean
  /**
   * Whether playback is running, so the play button shows ⏸ and is named "pause" (Plan 7 part 2 spec §8,
   * umbrella rule 3).
   */
  playing: boolean
  /**
   * Whether the session is awaiting a claimed compile for an available leg that holds frames or is rewinding
   * (`LegView.awaitingRun`): true while `stepText` carries `— recompiling`.
   */
  recompiling: boolean
  /**
   * The continue button's label, or `null` for NO BUTTON AT ALL. Whether asking the worker for more
   * frames would achieve anything is exactly `continueLabel !== null` — there is no separate
   * `canExtend` flag carrying the same fact under a second name; `step-controls.ts`'s `update` checks
   * `continueLabel` directly.
   */
  continueLabel: string | null
  stepText: string
  /**
   * The form of `stepText` that a view which must not reflow sizes its line by (hidden-recording spec §11 call 23).
   * **IT IS THE SAME FROM A RUN'S FIRST STEP TO ITS END OR ITS CAP** where `total` is known: the run's length as its
   * count, then the words of a stop at the cap where the run is to meet one, else the ` …` of a head that waits. So
   * what follows the line stays as steps come in and as the recording ends. ` — recompiling` and a link's pending
   * position are in place of those words while they last.
   *
   * **` — earlier steps dropped` IS NOT IN IT, SO THE LINE CAN GROW AT THE OLDEST KEPT STEP.** A press takes the
   * head there, or a play that walks on it after two races (that spec's §5.3). Room for the words would come with the
   * first step dropped, which no one pressed for, or be a gap in every long run.
   */
  stepTextWidest: string
  /**
   * The step `stepText` names, as it is written there right after `step `, and the longest such count the run comes to,
   * its `total` or its newest step's; `null` where `stepText` names no step, as `not run` or a reason does. A view
   * that holds the count's room sizes it by `widest`, so a smaller count's digits move and the words after them do not.
   */
  stepCount: { shown: string; widest: string } | null
}

/**
 * How the recording stopped, as one line the user can act on.
 *
 * A SENTENCE PER STOP REASON, because they are different facts. A spent cursor cap needs the cap raised, and a depth
 * refusal cannot be continued at all (`trace.rs`'s `LambdaCursor::raise_cap`). The rxm leg's three full caps are the
 * depth refusal's kind — no continue — and each names its cap (`RecordEnd`'s doc, Plan 7 part 5 spec amendment 10).
 */
function doneText(done: RecordEnd): string {
  switch (done) {
    case 'ended':
      return ''
    case 'capped':
      return ' — stopped at the step cap'
    case 'depth-refused':
      return ' — the term is deeper than the reducer allows'
    case 'stack-full':
      return ' — the call stack is full'
    case 'heap-full':
      return ' — the heap is full'
    case 'memory-full':
      return ' — its saved call frames are full'
    case 'memory-limit':
      return ' — the term has grown past the memory limit'
  }
}

/**
 * Whether asking the worker to record further could achieve anything.
 *
 * THE ONE PLACE THIS IS DECIDED. `▶` at the recorded frontier and the `[continue]` button are the
 * same operation with different labels, so they must not each carry their own idea of when it is
 * available — `depth-refused` in particular is a case where continuing provably cannot help, and a
 * second copy of that list is how one of the two ends up offering it anyway.
 *
 * `awaitingRun` IS A PARAMETER HERE RATHER THAN A CHECK INSIDE `controlState`, AND NOT BECAUSE
 * `transport.ts`'S CALL WOULD OTHERWISE MISBEHAVE — it could not. That caller is the frontier `▶`
 * click handler, which cannot reach this gate's `awaitingRun` half: `stepControls` renders the
 * forward button off whenever `canForward` is false (`disabled`, or `aria-disabled` with its press
 * dropped), and while `awaitingRun` holds `canForward` reduces to `head < length - 1`, exactly where
 * `hist.forward()` succeeds and short-circuits before this gate is consulted. The repaint that sets
 * the flag is synchronous, so no click lands in between.
 *
 * IT IS A PARAMETER ANYWAY, BECAUSE THIS FUNCTION IS THE ONE PLACE AVAILABILITY IS DECIDED: one gate
 * rather than two. What makes `transport.ts`'s copy unreachable is a rendering decision in
 * `step-controls.ts` — a module this one does not own and does not get to depend on. A narrower rule
 * here would be a second opinion about the same question, held correct only by a distant file's
 * current choice.
 */
export function canRecordFurther(done: RecordEnd | null, awaitingRun: boolean): boolean {
  return !awaitingRun && done === 'capped'
}

/** `c` with every step control off, and what its run is at as it was: the rows on screen are still that run's. */
export function stepsOff(c: ControlState): ControlState {
  return {
    ...c,
    canBack: false,
    canForward: false,
    canToNewest: false,
    canPlay: false,
    canRestart: false,
    waiting: false,
    running: false,
    rewinding: false,
    continueLabel: null,
  }
}

export function controlState(v: LegView): ControlState {
  if (!v.available) {
    return {
      canBack: false,
      canForward: false,
      canToNewest: false,
      canPlay: false,
      canRestart: false,
      waiting: false,
      running: false,
      rewinding: false,
      playing: false,
      recompiling: false,
      continueLabel: null,
      stepText: v.reason,
      stepTextWidest: v.reason,
      stepCount: null,
    }
  }

  // `depth-refused` IS ABSENT FROM THIS LIST DELIBERATELY, and it is the one case worth stating out
  // loud: `raise_cap` refuses to clear `depth_capped`, so a continue button would offer something
  // that provably cannot work. No button, rather than a disabled-looking one. `canRecordFurther` is
  // the actual gate. **ONLY WHERE THE HEAD MEETS THE STOP** (hidden-recording spec §11 call 12): the lookahead reaches
  // it first, and a button shown then would say that steps the user has not reached are recorded.
  const atNewest = v.length > 0 && v.head === v.length - 1
  const continueLabel = canRecordFurther(v.done, v.awaitingRun) && atNewest ? 'continue' : null

  const waiting = atNewest && v.done === null && !v.awaitingRun
  const running = v.running && !v.awaitingRun
  const recompiling = (v.length > 0 || v.rewinding) && v.awaitingRun
  // A CAP IS NOT AN END: the run goes on past it, so the line keeps compile's length for TM and rxm, and none for λ and
  // clif, until the recording ends and its newest step is the run's length.
  const ended = v.done !== null && v.done !== 'capped'
  const of = ended ? ` of ${n(v.newestStep)}` : v.total === null ? '' : ` of ${n(v.total)}${v.totalCapped ? '+' : ''}`
  // THE READOUT SAYS WHAT THE USER DID; THE FIELD NAMES WHAT IS TRUE OF THE SESSION. They are the
  // same state from the two ends, and this is the existing narration rather than a second channel.
  // **A LINK'S PENDING POSITION SAYS WHERE THE LEG IS GOING IN PLACE OF HOW ITS RECORDING STOPPED** (Plan 7 part 6a
  // spec §5.4): the leg runs to the link's step, or to the run's end or the cap short of it, which the link's notice
  // names. **NEITHER IT NOR ` …` WHILE THE LEG HOLDS ONLY THE STEP 0 ITS BUILD REPLY CARRIED** (recompile-flash
  // design): the line then reads no longer than the one it turns into, where the tail could wrap the view's header and
  // move its panels until the first chunk.
  const started = v.length > 1 || v.done !== null
  // At most one tail, the first that applies, those of every step before those of one.
  const everywhere =
    (v.awaitingRun ? ' — recompiling' : '') ||
    (v.pending !== null && started ? ` — going to step ${n(v.pending)} from the link` : '')
  const dropped = v.evicted ? ' — earlier steps dropped' : ''
  const tail =
    everywhere ||
    (atNewest && v.done !== null ? doneText(v.done) : '') ||
    (atNewest && v.done === null && started ? ' …' : '') ||
    (v.head === 0 ? dropped : '')
  const none = v.length === 0 && !v.rewinding
  const longest = n(Math.max(v.newestStep, v.total ?? 0))
  const stop = doneText(v.done ?? (v.totalCapped ? 'capped' : 'ended'))
  const widestTail = everywhere || stop || ' …'

  return {
    canBack: v.head > 0,
    // `▶` STAYS LIVE AT THE FRONTIER WHEN THERE IS MORE TO RECORD. Forward means forward whether the
    // next frame has been recorded yet or not — `transport.ts` turns a frontier `▶` into the same
    // `extend` request `[continue]` sends, or, on a run still recording, into a step owed. Gating this on recorded
    // frames alone would leave those branches unreachable: the button would be disabled at exactly the moment it had
    // something to do. **ONCE IT OWES THE STEP IT IS OFF**, and waits for it.
    canForward: v.head < v.length - 1 || canRecordFurther(v.done, v.awaitingRun) || (waiting && !v.stepOwed),
    canToNewest: v.head < v.length - 1 || running || (v.length > 0 && v.done === null && !v.awaitingRun),
    canPlay: v.length > 1,
    canRestart: v.length > 0,
    waiting,
    running,
    rewinding: v.rewinding && !v.awaitingRun,
    playing: v.playing,
    recompiling,
    continueLabel,
    stepText: none
      ? 'not run'
      : v.length > 0
        ? `step ${n(v.currentStep)}${of}${tail}`
        : `step 0${of}${v.awaitingRun ? ' — recompiling' : ' …'}`,
    stepTextWidest: none ? 'not run' : `step ${longest}${of}${widestTail}`,
    stepCount: none ? null : { shown: v.length > 0 ? n(v.currentStep) : '0', widest: longest },
  }
}
