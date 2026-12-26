import { type LegKey, legOfKey } from './flag-keys'
import { n } from './format'
import { LEG_NAME, LEGS } from './legs'
import { type PaneKind, VIEW_LEG } from './panes'
import type { Leg, RecordEnd, RunReply } from './protocol'
import { isLegHeld, type LegState } from './sessions'
import type { Positions } from './share-link'

/**
 * A LINK'S POSITIONS, HELD UNTIL THE FRAMES REACH THEM — Plan 7 part 6a spec §5.4, hidden-recording spec §5.6. A link
 * names a step per program leg; the opener's run records them, and each is applied as the frames that hold it arrive,
 * run to, or clamped, as the run allows.
 *
 * **A POSITION IS PENDING ON ITS LEG, AS `LegState.pending`**, where the leg's step line reads it and a gesture on the
 * leg's step controls takes it away (`transport.ts`). This holds the rest: which compile the link's positions belong
 * to, those no leg on the page has, and whether the run has come far enough to run a leg to one.
 *
 * **EVERY WAY A LINK'S POSITIONS END BUT A GESTURE IS A RECOMPILE, AND ONE REPLY ANSWERS THEM ALL.** A keystroke, an
 * encoding chosen, an example picked, another link and an open's undo each replace the program, so each supersedes the
 * link's compile, and the first reply of the next one drops every position (`onReply`).
 *
 * **NO DOM, SO IT IS TESTED IN NODE**, against the replies a session worker sends.
 */

/**
 * A leg stopped short of its link's step: the step the link named, the step it shows instead, and why — **THE LEG'S
 * OWN `RecordEnd`**, so that the notice names the stop the leg's step line names (`controls.ts`'s `doneText`).
 */
export type Short = { readonly leg: Leg; readonly wanted: number; readonly shown: number; readonly why: RecordEnd }

/**
 * Where a link's step lies, by the end of the leg's run: **A PHRASE PER END, AS THE STEP LINE HAS A SENTENCE PER END**
 * (6a spec §5.4). A depth refusal and a full stack, heap or frames cap are stops a step cap cannot lift, so "past the
 * end of this run" would hide the stop the step line names. A fault is `ended`, since the run did end there, and its
 * text is the leg's value. **KEYED BY EVERY `RecordEnd`**, so an end added there is a type error here until it has
 * words, rather than reading as the run's end.
 */
const WHY: Readonly<Record<RecordEnd, string>> = {
  ended: 'past the end of this run',
  capped: 'past the step cap',
  'depth-refused': "past the reducer's depth limit",
  'stack-full': "past the call stack's cap",
  'heap-full': "past the heap's cap",
  'memory-full': "past the saved call frames' cap",
  'memory-limit': 'past the memory limit',
}

/** `a`, `a and b`, `a, b and c`. */
const listed = (items: readonly string[]): string =>
  items.length < 2 ? (items[0] ?? '') : `${items.slice(0, -1).join(', ')} and ${items.at(-1)}`

/**
 * Of `shorts`, those of a leg a view in `shown` binds, which the open's notice names. **AN LLVM VIEW SHOWS THE RXM
 * RUN**, whose frames it draws, so an rxm position cut short is said with only an llvm view open; a leg no view shows
 * is not, as nothing on the page reads it.
 */
export function viewedShorts(shorts: readonly Short[], shown: readonly PaneKind[]): Short[] {
  const legs = new Set(shown.flatMap((kind) => (kind === 'source' ? [] : [VIEW_LEG[kind]])))
  return shorts.filter((short) => legs.has(short.leg))
}

/**
 * What the open's notice says about the legs stopped short of the link's steps — spec §5.4's note of 2026-10-01: each
 * leg, why it stopped, and the step it shows. **ONE LEG IN THE WORDS IT HAD BEFORE THE NOTE**; several stopped for the
 * same reason in one clause, naming the leg of each step shown; and a clause for each reason, the one with the first
 * leg first. The legs go in `LEGS`' order, whatever order they stopped in.
 */
export function shortNotice(shorts: readonly Short[]): string {
  const clauses: Short[][] = []
  for (const short of [...shorts].sort((a, b) => LEGS.indexOf(a.leg) - LEGS.indexOf(b.leg))) {
    const clause = clauses.find((c) => c[0]?.why === short.why)
    if (clause === undefined) clauses.push([short])
    else clause.push(short)
  }
  const said = clauses.map((clause) => {
    const [first] = clause as [Short, ...Short[]]
    if (clause.length === 1) {
      return `${LEG_NAME[first.leg]} step ${n(first.wanted)} is ${WHY[first.why]} — showing step ${n(first.shown)}`
    }
    const wanted = listed(clause.map((s) => `${LEG_NAME[s.leg]} step ${n(s.wanted)}`))
    const shown = listed(clause.map((s) => `${LEG_NAME[s.leg]} step ${n(s.shown)}`))
    return `${wanted} are ${WHY[first.why]} — showing ${shown}`
  })
  return `the link's ${said.join('; its ')}`
}

export type PositionsDeps = {
  /** The key of the program's run of `leg`, whose step the link has: a view may still show the run it waits to leave. */
  readonly keyOf: (leg: Leg) => LegKey
  /** The leg under that key, or `undefined` while the page holds none, its views hidden. */
  readonly legOf: (leg: Leg) => LegState<unknown> | undefined
  /** Run the leg to step `to` as ⏭'s press runs it to its end (`sessions.ts`'s `startRun`). */
  readonly run: (leg: Leg, to: number) => void
  /** Whether the program session is awaiting a run: nothing can be recorded further while it is. */
  readonly awaitingRun: () => boolean
  /** Say every leg stopped short of its link's step so far in this open, in the order they stopped. */
  readonly short: (shorts: readonly Short[]) => void
  /** Repaint: a seek moves every view of the leg. */
  readonly draw: () => void
}

export class LinkPositions {
  readonly #deps: PositionsDeps
  /** The generation of the link's compile, or `null` when no link's positions are held. */
  #gen: number | null = null
  /** The positions not yet given to a leg: all of them, until the link's compile says which legs exist. */
  #held: Positions = {}
  /**
   * Those of legs dropped on the way there, their views hidden, each for the leg made once a view of it is back. **APART
   * FROM `#held`**, whose positions are given at the link's `compiled` alone, and only to a leg that compile built.
   */
  readonly #kept = new Map<LegKey, number>()
  /** The legs stopped short of their link's steps in this open, which its one notice names together. */
  #shorts: Short[] = []
  /** Whether the link's compile has posted its first `result`, which ends the λ, rxm and TM legs' first fills. */
  #resulted = false
  /** Each post-result leg's epoch at a `result` that came since its stepper exists (`onReply`). */
  #postEpoch: { clif?: number; asm?: number } = {}

  constructor(deps: PositionsDeps) {
    this.#deps = deps
  }

  /**
   * Hold a link's `positions` for the compile of generation `gen`, the compile of the link's program — a pasted link's
   * open scheduled it, and at start-up `main()` did — in place of any other link's (spec §5.4). **BEFORE THAT COMPILE'S
   * `compiled` REPLY**, which gives each leg its position.
   */
  hold(gen: number, positions: Positions): void {
    this.#drop()
    this.#gen = gen
    this.#held = positions
  }

  /**
   * Drop `leg`'s position, held or pending, and keep the other legs': for a choice that replaces `leg`'s run alone,
   * which no recompile's reply follows to drop them all. **HELD TOO**: left held, the link's `compiled` would give the
   * leg a step of the run the choice replaced.
   */
  forget(leg: Leg): void {
    const held = { ...this.#held }
    delete held[leg]
    this.#held = held
    for (const key of this.#kept.keys()) if (legOfKey(key) === leg) this.#kept.delete(key)
    delete this.#deps.legOf(leg)?.pending
  }

  /** `key`'s leg goes with `step` pending on it: keep the step until the leg is made again (`take`). */
  keep(key: LegKey, step: number): void {
    this.#kept.set(key, step)
  }

  /** The step kept for `key`'s leg, now made again, if there is one: it is pending on that leg from here on. */
  take(key: LegKey): number | undefined {
    const step = this.#kept.get(key)
    this.#kept.delete(key)
    return step
  }

  /**
   * Drop every position, held or pending: a recompile's, or a compile that answered with no run. One pending on a leg
   * that is not the one chosen goes as the legs are reset (`resetLegs`).
   */
  #drop(): void {
    this.#gen = null
    this.#held = {}
    this.#kept.clear()
    this.#shorts = []
    this.#resulted = false
    this.#postEpoch = {}
    for (const leg of LEGS) delete this.#deps.legOf(leg)?.pending
  }

  /**
   * The link's steps not yet reached, for the session's generation `gen` — spec §5.1's note of 2026-10-01: held
   * while the link's compile runs, and after it pending on their legs, or kept while a leg's views are hidden, until the
   * frames reach them. **NONE FOR ANY OTHER GENERATION**: an edit claims the next one at once, so a step still pending
   * then is the earlier program's, until the new compile's first reply drops it (`onReply`).
   */
  pendingFor(gen: number): Positions {
    if (gen !== this.#gen) return {}
    const steps: { [L in Leg]?: number } = { ...this.#held }
    for (const leg of LEGS) {
      const step = this.#deps.legOf(leg)?.pending ?? this.#kept.get(this.#deps.keyOf(leg))
      if (step !== undefined) steps[leg] = step
    }
    return steps
  }

  /**
   * Hear a reply of the program session, after the app has taken it in: the frames are in their rings by now. **AFTER
   * THE RUN'S FIRST `result`, EVERY REPLY OF THE LINK'S COMPILE ASKS FOR THE NEXT RUN** (`#runNext`): a run that
   * reaches its step, one a gesture stops and one ↺ rewinds post no `result`, and the frames that follow are what say
   * the leg runs no longer.
   *
   * **A REPLY OF ANOTHER GENERATION ENDS THE LINK'S POSITIONS**: the program session answers only its current
   * generation, so it is a recompile's, and a recompile drops them (spec §5.4). Until it answers, the step line says the
   * leg is recompiling in place of where it was going. **A `clif-load` IS NO GENERATION'S**: it says whether the worker
   * holds the CLIF package, so it ends nothing, and nor does an `asm-load` or an `llvm-load`.
   */
  onReply(reply: RunReply): void {
    if (
      this.#gen === null ||
      reply.kind === 'lambda-tree' ||
      reply.kind === 'clif-load' ||
      reply.kind === 'asm-load' ||
      reply.kind === 'llvm-load'
    )
      return
    if (reply.gen !== this.#gen) {
      this.#drop()
      return
    }
    switch (reply.kind) {
      case 'compiled':
        // A POSITION FOR A DECLINED LEG IS DROPPED SILENTLY: the leg's view already says why it is absent. **SO IS STEP
        // 0**, which the reply has already put in the leg's ring, where the run opens: held, the step line would say the
        // leg is going to the step it shows until its first chunk came.
        for (const leg of LEGS) {
          const step = this.#held[leg]
          const key = this.#deps.keyOf(leg)
          if (step === undefined || step === 0 || !reply.statuses[key]?.available) continue
          const state = this.#deps.legOf(leg)
          // The leg's views were hidden while the link compiled.
          if (state === undefined) this.keep(key, step)
          else state.pending = step
        }
        this.#held = {}
        return
      case 'frames':
        this.#frames(reply.leg)
        break
      case 'result': {
        this.#resulted = true
        // Post-result legs run only once their stepper exists (frames in ring) and not while held.
        for (const leg of ['clif', 'asm'] as const) {
          const state = this.#deps.legOf(leg)
          if (state !== undefined && state.hist.length > 0 && !isLegHeld(state)) this.#postEpoch[leg] = state.epoch
        }
        break
      }
      case 'clif-listing': {
        // **A LEG TOLD WHY IT HAS NO LISTING HAS NO STEPPER TO RUN TO ITS POSITION**, so the position goes with no
        // notice, as a declined leg's does: the leg's view says why. Of the leg's epoch only, as `replies.ts` takes it.
        const clif = this.#deps.legOf('clif')
        if (reply.listing === null && reply.key === this.#deps.keyOf('clif') && reply.epoch === clif?.epoch)
          delete clif.pending
        break
      }
      case 'asm-listing': {
        const asm = this.#deps.legOf('asm')
        if (!reply.executable && reply.key === this.#deps.keyOf('asm') && reply.epoch === asm?.epoch) delete asm.pending
        break
      }
      case 'no-session':
      case 'worker-error':
        this.#drop()
        return
      default:
        break
    }
    if (this.#resulted) this.#runNext()
  }

  /**
   * A leg's frames arrived. **ONCE THE RING HOLDS THE POSITION, THE HEAD GOES THERE AND IT IS SPENT** — mid-recording
   * too, onto the newest frame as well: a seek does not follow, so the rest of the recording does not move the view,
   * and the ring never drops the frame under the head (`History`'s `#evict`). A position the ring has already dropped
   * lands on the oldest kept step.
   *
   * **A RUN TO IT ENDS THERE**: the worker's run stopped at `to`, so `running` goes as a `stop` would take it, and the
   * seek stops the ring following (hidden-recording plan call P1).
   *
   * **A RECORDING THAT STOPPED SHORT OF IT, AT ANY END, CLAMPS IT**: the leg stays on its last step, and the open's
   * notice says so, naming the leg's end as its step line does. A link's run stops at the cap and never raises it.
   */
  #frames(leg: Leg): void {
    const state = this.#deps.legOf(leg)
    const wanted = state?.pending
    if (state === undefined || wanted === undefined || state.hist.length === 0) return
    const newest = state.hist.newestStep
    if (newest >= wanted) {
      state.hist.seek(wanted - state.hist.oldestStep)
      state.running = false
      delete state.pending
      this.#deps.draw()
      return
    }
    if (state.done !== null) this.#stop(leg, state, wanted, state.done)
  }

  /**
   * Run the first leg in `LEGS`' order still short of its position, clif and asm each once it can run (`onReply`).
   * **NOT BEFORE THE RUN'S FIRST `result`**, which ends the other legs' first fills (`onReply`). **AND ONE AT A TIME:
   * NONE WHILE ANY LEG OF THE SESSION RUNS**, by `LegState.running`, the page's own flag, so that two runs do not
   * interleave, and a leg a gesture or ↺ took from its run, which posts no `done`, does not hold up the rest.
   */
  #runNext(): void {
    if (this.#deps.awaitingRun() || LEGS.some((leg) => this.#deps.legOf(leg)?.running)) return
    for (const leg of LEGS) {
      const state = this.#deps.legOf(leg)
      if (state?.pending === undefined || state.done !== null) continue
      if ((leg === 'clif' || leg === 'asm') && state.epoch !== this.#postEpoch[leg]) continue
      this.#deps.run(leg, state.pending)
      return
    }
  }

  /**
   * Spend `leg`'s position, `wanted`, where it stopped short, and say how far short, at which step: **WITH EVERY LEG
   * STOPPED SHORT BEFORE IT IN THIS OPEN**, since the open's clamps share one notice (spec §5.4's note of 2026-10-01),
   * and a later one would otherwise draw over the earlier unseen and unheard.
   *
   * **THE HEAD GOES TO THE LEG'S LAST STEP**, which is where the spec puts it: a run opens on step 0, and the head has
   * stayed there, on the oldest step kept, or on the newest the link's run followed, since what else could move it —
   * this position, reached, or a gesture on the leg's step controls — would have spent it or taken it away.
   */
  #stop(leg: Leg, state: LegState<unknown>, wanted: number, why: RecordEnd): void {
    state.hist.seek(state.hist.length - 1)
    delete state.pending
    this.#deps.draw()
    this.#shorts.push({ leg, wanted, shown: state.hist.currentStep, why })
    this.#deps.short([...this.#shorts])
  }
}
