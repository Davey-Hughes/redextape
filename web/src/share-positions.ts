import { LAMBDA_KEY, type LegKey, legOfKey, type NamedRun, runName } from './flag-keys'
import { n } from './format'
import { isStepperLeg, LEGS } from './legs'
import type { LeafId } from './panes'
import { DEFAULT_SETTINGS } from './program-store'
import type { Leg, RecordEnd, RunReply } from './protocol'
import { isLegHeld, type LegState } from './sessions'
import { firstViewOf, type OpenedLink, type SharePayload } from './share-link'
import { type FlagKind, lineFromSettings, type OldSettings } from './view-flags'
import { ownOf, viewsOfLeg, type Workspace, withSettingsAsFlags } from './workspace'

/**
 * A LINK'S POSITIONS, HELD UNTIL THE FRAMES REACH THEM — Plan 7 part 6a spec §5.4, hidden-recording spec §5.6. A link
 * names a step for each run its views show; the opener's runs record them, and each is applied as the frames that hold
 * it arrive, run to, or clamped, as the run allows.
 *
 * **A POSITION IS PENDING ON ITS LEG, AS `LegState.pending`**, where the leg's step line reads it and a gesture on the
 * leg's step controls takes it away (`transport.ts`). This holds the rest: which compile the link's positions belong
 * to, those no leg on the page has, and whether the run has come far enough to run a leg to one.
 *
 * **EVERY WAY A LINK'S POSITIONS END BUT A GESTURE IS A RECOMPILE, AND ONE REPLY ANSWERS THEM ALL.** A keystroke, a
 * currying chosen, an example picked, another link and an open's undo each replace the program, so each supersedes the
 * link's compile, and the first reply of the next one drops every position (`onReply`).
 *
 * **NO DOM, SO IT IS TESTED IN NODE**, against the replies a session worker sends.
 */

/** The key of the run a view of `kind` with `line` shows. */
type KeyOf = (kind: FlagKind, line: string) => LegKey

/**
 * The runs the views of `ws` show, by leg: `first`, the one a link's `positions` has the step of, and each view's own.
 * **A LEG THAT NO VIEW SHOWS RUNS AT `settings`**, for the results line.
 */
const linkRuns = (ws: Workspace, settings: OldSettings, keyOf: KeyOf, llvmOnRxm?: boolean) =>
  LEGS.map((leg) => {
    if (leg === 'lambda') return { leg, first: LAMBDA_KEY, views: [] }
    const views = viewsOfLeg(ws, leg).map(({ leaf, kind, line }) => ({ leaf, key: keyOf(kind, line) }))
    const line = firstViewOf(ws, leg, llvmOnRxm)?.line ?? lineFromSettings(leg, settings)
    return { leg, first: keyOf(leg, line), views }
  })

/**
 * The steps a link to `ws` carries. `stepOf` says where a run stands, `undefined` for one with no step to give.
 *
 * **IT HAS AN LLVM STEP EXACTLY WHERE IT SHOWS AN LLVM VIEW**, 0 for a run with none to give, where it opens. A link
 * with an llvm view and no llvm step is read as one from before llvm views had runs of their own (`OpenedLink`), and a
 * page from then opens any link with an llvm step as its program alone.
 */
export function stepsByView(
  ws: Workspace,
  keyOf: KeyOf,
  stepOf: (key: LegKey) => number | undefined,
): Pick<SharePayload, 'positions' | 'steps'> {
  const positions: { [L in Leg]?: number } = {}
  const steps: [LeafId, number][] = []
  for (const { leg, first, views } of linkRuns(ws, DEFAULT_SETTINGS, keyOf)) {
    if (leg === 'llvm' && views.length === 0) continue
    const unrun = leg === 'llvm' ? 0 : undefined
    const step = stepOf(first) ?? unrun
    if (step !== undefined) positions[leg] = step
    for (const { leaf, key } of views) {
      const own = key === first ? undefined : (stepOf(key) ?? unrun)
      if (own !== undefined) steps.push([leaf, own])
    }
  }
  return { positions, ...(steps.length === 0 ? {} : { steps: Object.fromEntries(steps) }) }
}

/**
 * The steps `opened` has, by the runs they are steps of. **NONE OF AN LLVM RUN WHERE ITS LLVM VIEWS SHOWED RXM RUNS**
 * (`OpenedLink`'s `llvmOnRxm`): they open at the start. Such a link's `rxm` position goes to the run it is a step of,
 * at an llvm view's flags where that view came first, and an llvm view's own step to none: an rxm view on that run has
 * the same one.
 */
export function stepsByRun(opened: Extract<OpenedLink, { kind: 'whole' }>, keyOf: KeyOf): Map<LegKey, number> {
  const steps = new Map<LegKey, number>()
  const give = (key: LegKey, step: number | undefined): void => {
    if (step !== undefined && !steps.has(key)) steps.set(key, step)
  }
  const { steps: byView = {}, llvmOnRxm } = opened
  const ws = withSettingsAsFlags(opened.workspace, opened)
  for (const { leg, first, views } of linkRuns(ws, opened, keyOf, llvmOnRxm)) {
    if (llvmOnRxm && leg === 'llvm') continue
    give(first, opened.positions[leg])
    for (const { leaf, key } of views) give(key, ownOf(byView, leaf))
  }
  return steps
}

/** `runs` by leg, in `LEGS`' order, each leg's as they come. */
const byLeg = <T>(runs: Iterable<T>, keyOf: (run: T) => LegKey): T[] => {
  const place = (run: T): number => LEGS.indexOf(legOfKey(keyOf(run)))
  return [...runs].sort((a, b) => place(a) - place(b))
}

/**
 * A leg stopped short of its link's step: the step the link named, the step it shows instead, and why — **THE LEG'S
 * OWN `RecordEnd`**, so that the notice names the stop the leg's step line names (`controls.ts`'s `doneText`).
 */
export type Short = { readonly key: LegKey; readonly wanted: number; readonly shown: number; readonly why: RecordEnd }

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
 * Of `shorts`, those of the runs `shown`, which the open's notice names. One of a run no view shows is not said, as
 * nothing on the page reads it.
 */
export const viewedShorts = (shorts: readonly Short[], shown: readonly LegKey[]): Short[] =>
  shorts.filter(({ key }) => shown.includes(key))

/**
 * What the open's notice says about the legs stopped short of the link's steps — spec §5.4's note of 2026-10-01: each
 * leg, why it stopped, and the step it shows. **ONE LEG IN THE WORDS IT HAD BEFORE THE NOTE**; several stopped for the
 * same reason in one clause, naming the leg of each step shown; and a clause for each reason, the one with the first
 * leg first. The legs go in `LEGS`' order, whatever order they stopped in, and two runs of one leg as `shown`, the runs
 * on the page, has them.
 */
export function shortNotice(shorts: readonly Short[], shown: readonly NamedRun[]): string {
  const place = ({ key }: Short): number => shown.findIndex((run) => run.key === key)
  const name = ({ key }: Short): string => runName(shown.find((run) => run.key === key) ?? { key, flags: '' }, shown)
  const clauses: Short[][] = []
  const inPlace = [...shorts].sort((a, b) => place(a) - place(b))
  for (const short of byLeg(inPlace, ({ key }) => key)) {
    const clause = clauses.find((c) => c[0]?.why === short.why)
    if (clause === undefined) clauses.push([short])
    else clause.push(short)
  }
  const said = clauses.map((clause) => {
    const [first] = clause as [Short, ...Short[]]
    if (clause.length === 1) {
      return `${name(first)} step ${n(first.wanted)} is ${WHY[first.why]} — showing step ${n(first.shown)}`
    }
    const wanted = listed(clause.map((s) => `${name(s)} step ${n(s.wanted)}`))
    const shown = listed(clause.map((s) => `${name(s)} step ${n(s.shown)}`))
    return `${wanted} are ${WHY[first.why]} — showing ${shown}`
  })
  return `the link's ${said.join('; its ')}`
}

export type PositionsDeps = {
  /**
   * Whether a view or the results line is to show `key`'s run, on the page or parked. **ONE THAT ITS VIEWS WAIT TO
   * LEAVE IS NOT**: it keeps its step pending, so that its step line stays as it is, and goes no further towards it.
   */
  readonly wanted: (key: LegKey) => boolean
  /** The legs the page holds. The run of a hidden view has none. */
  readonly legs: () => ReadonlyMap<LegKey, LegState<unknown>>
  /** Run `key`'s leg to step `to` as ⏭'s press runs it to its end (`sessions.ts`'s `startRun`). */
  readonly run: (key: LegKey, to: number) => void
  /** Whether the program session is awaiting a run: nothing can be recorded further while it is. */
  readonly awaitingRun: () => boolean
  /** Say every leg stopped short of its link's step so far in this open, in the order they stopped. */
  readonly short: (shorts: readonly Short[]) => void
  /** Repaint: a seek moves every view of the leg. */
  readonly draw: () => void
}

/** Whether `key`'s stepper is built only after the run's `result`. */
const isPostResult = (key: LegKey): boolean => isStepperLeg(legOfKey(key))

export class LinkPositions {
  readonly #deps: PositionsDeps
  /** The generation of the link's compile, or `null` when no link's positions are held. */
  #gen: number | null = null
  /**
   * The runs the link has a step of, in the order they are run to it: `LEGS`' order, then the order held. **BY KEY AND
   * NOT BY LEG**, here and below, since the page can have several runs of a leg.
   */
  #keys: readonly LegKey[] = []
  /** The positions not yet given to a leg: all of them, until the link's compile says which legs exist. */
  readonly #held = new Map<LegKey, number>()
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
  readonly #postEpoch = new Map<LegKey, number>()

  constructor(deps: PositionsDeps) {
    this.#deps = deps
  }

  /**
   * Hold a link's `positions` for the compile of generation `gen`, the compile of the link's program — a pasted link's
   * open scheduled it, and at start-up `main()` did — in place of any other link's (spec §5.4). **BEFORE THAT COMPILE'S
   * `compiled` REPLY**, which gives each leg its position.
   */
  hold(gen: number, positions: ReadonlyMap<LegKey, number>): void {
    this.#drop()
    this.#gen = gen
    this.#keys = byLeg(positions.keys(), (key) => key)
    for (const [key, step] of positions) this.#held.set(key, step)
  }

  /**
   * Drop the position of `key`'s run, held or pending, and keep the others': for a change that has a view show that run
   * in place of another, where no recompile's reply follows to drop them all. A view that comes to a run by a choice
   * opens it where a run opens, though a link had a step of it before.
   */
  forget(key: LegKey): void {
    this.#held.delete(key)
    this.#kept.delete(key)
    delete this.#leg(key)?.pending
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

  readonly #leg = (key: LegKey): LegState<unknown> | undefined => this.#deps.legs().get(key)

  /** Drop every position, held or pending: a recompile's, or a compile that answered with no run. */
  #drop(): void {
    this.#gen = null
    this.#keys = []
    this.#held.clear()
    this.#kept.clear()
    this.#shorts = []
    this.#resulted = false
    this.#postEpoch.clear()
    for (const leg of this.#deps.legs().values()) delete leg.pending
  }

  /**
   * The link's steps not yet reached, for the session's generation `gen` — spec §5.1's note of 2026-10-01: held
   * while the link's compile runs, and after it pending on their legs, or kept while a leg's views are hidden, until the
   * frames reach them. **NONE FOR ANY OTHER GENERATION**: an edit claims the next one at once, so a step still pending
   * then is the earlier program's, until the new compile's first reply drops it (`onReply`).
   */
  pendingFor(gen: number): Map<LegKey, number> {
    const steps = new Map<LegKey, number>()
    if (gen !== this.#gen) return steps
    for (const key of this.#keys) {
      const step = this.#leg(key)?.pending ?? this.#held.get(key) ?? this.#kept.get(key)
      if (step !== undefined && this.#deps.wanted(key)) steps.set(key, step)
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
        for (const [key, step] of this.#held) {
          if (step === 0 || !this.#deps.wanted(key) || !reply.statuses[key]?.available) continue
          const state = this.#leg(key)
          // The leg's views were hidden while the link compiled.
          if (state === undefined) this.keep(key, step)
          else state.pending = step
        }
        this.#held.clear()
        return
      case 'frames':
        this.#frames(reply.key)
        break
      case 'result': {
        this.#resulted = true
        // Post-result legs run only once their stepper exists (frames in ring) and not while held.
        for (const key of this.#keys.filter(isPostResult)) {
          const state = this.#leg(key)
          if (state !== undefined && state.hist.length > 0 && !isLegHeld(state)) this.#postEpoch.set(key, state.epoch)
        }
        break
      }
      case 'clif-listing':
      case 'asm-listing':
      case 'llvm-listing': {
        // **A LEG TOLD THAT IT HAS NO STEPPER HAS NOTHING TO RUN TO ITS POSITION**, so the position goes with no
        // notice, as a declined leg's does: the leg's view says why. Of the leg's epoch only, as `replies.ts` takes it.
        const stepper = reply.kind === 'asm-listing' ? reply.executable : reply.error === null
        const state = this.#leg(reply.key)
        if (!stepper && reply.epoch === state?.epoch) delete state.pending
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
  #frames(key: LegKey): void {
    const state = this.#leg(key)
    const wanted = state?.pending
    if (state === undefined || wanted === undefined || state.hist.length === 0 || !this.#deps.wanted(key)) return
    const newest = state.hist.newestStep
    if (newest >= wanted) {
      state.hist.seek(wanted - state.hist.oldestStep)
      state.running = false
      delete state.pending
      this.#deps.draw()
      return
    }
    if (state.done !== null) this.#stop(key, state, wanted, state.done)
  }

  /**
   * Run the first leg in the order of `#keys` still short of its position, a stepper leg's once it can run
   * (`onReply`). **NOT BEFORE THE RUN'S FIRST `result`**, which ends the other legs' first fills (`onReply`). **AND ONE
   * AT A TIME: NONE WHILE ANY LEG OF THE SESSION RUNS**, by `LegState.running`, the page's own flag, so that two runs
   * do not interleave, and a leg a gesture or ↺ took from its run, which posts no `done`, does not hold up the rest.
   */
  #runNext(): void {
    if (this.#deps.awaitingRun() || [...this.#deps.legs().values()].some(({ running }) => running)) return
    for (const key of this.#keys) {
      const state = this.#leg(key)
      if (state?.pending === undefined || state.done !== null || !this.#deps.wanted(key)) continue
      if (isPostResult(key) && state.epoch !== this.#postEpoch.get(key)) continue
      this.#deps.run(key, state.pending)
      return
    }
  }

  /**
   * Spend the position of `key`'s leg, `wanted`, where it stopped short, and say how far short, at which step: **WITH
   * EVERY LEG STOPPED SHORT BEFORE IT IN THIS OPEN**, since the open's clamps share one notice (spec §5.4's note of
   * 2026-10-01), and a later one would otherwise draw over the earlier unseen and unheard.
   *
   * **THE HEAD GOES TO THE LEG'S LAST STEP**, which is where the spec puts it: a run opens on step 0, and the head has
   * stayed there, on the oldest step kept, or on the newest the link's run followed, since what else could move it —
   * this position, reached, or a gesture on the leg's step controls — would have spent it or taken it away.
   */
  #stop(key: LegKey, state: LegState<unknown>, wanted: number, why: RecordEnd): void {
    state.hist.seek(state.hist.length - 1)
    delete state.pending
    this.#deps.draw()
    this.#shorts.push({ key, wanted, shown: state.hist.currentStep, why })
    this.#deps.short([...this.#shorts])
  }
}
