import type { EditorView } from '@codemirror/view'
import type { AsmPane } from './asm-pane'
import type { AsmCompiled } from './asm-view'
import type { ClifPane } from './clif-pane'
import { DEFAULT_RXM_KEY, type LegKey, legOfKey, rxmKeyOf } from './flag-keys'
import { type HeadOf, headsOf } from './head-report'
import { setDecline, setLink } from './highlight'
import type { LambdaTrees } from './lambda-trees'
import { LEGS, unhandled } from './legs'
import { LinkIndex } from './link'
import type { LinkWiring } from './link-wiring'
import type { LlvmPane } from './llvm-pane'
import type { LlvmShown } from './llvm-view'
import type { PaneCollection } from './panes'
import type {
  ClifCompiled,
  ClifLoad,
  FramesReply,
  Leg,
  LegFrame,
  LegProgram,
  LegResult,
  McTarget,
  RecordEnd,
  RunReply,
} from './protocol'
import { LEG_FRAME_BYTES } from './protocol'
import type { ProgramResult } from './readout'
import { withoutPart } from './results'
import type { RxmPane } from './rxm-pane'
import { seedRxm } from './rxm-seed'
import {
  clearLegHold,
  defaultLegKey,
  isLegHeld,
  type LegAvailability,
  type LegState,
  type PaneView,
  rekeyLeg,
  resetLegs,
  type Session,
  type SessionLegs,
  startRun,
} from './sessions'
import type { TmPane } from './tm-pane'
import { seedTm } from './tm-seed'

/**
 * Views `draw()` seeds from the session, and removes, when it next draws them on the page: those a compile reached
 * while they were off the page, which `storeAndSetProgram` adds, and every CLIF view when a CLIF listing lands. Over
 * every program leg's views, so a view is put in without a cast and seeded because it is in the set, whatever its leg.
 */
export type UnseenViews = WeakSet<PaneView<LegFrame[keyof LegProgram]>>

/**
 * What a leg's newest frame gives way to when its recording ends at a full stack, heap or frames cap: the newest with
 * nothing next. **THE CAP REFUSED THE INSTRUCTION AT THE FRAME'S `pc` (rxm), `at` (clif) OR `followRow` (asm) AND
 * COUNTED NO STEP**, so the newest frame still names it as about to run, and no step will run it. Every other field is
 * the last step's own, an rxm `wrote` among them. **HERE, NOT IN THE CURSOR**: core's `RxmState::next` names the
 * refused instruction on purpose, as where the run stands, an asm leg posts no frame after the refusal, and here the
 * coverage gate sees it, which it cannot in the worker. A step cap keeps its `next`, since a continue runs that
 * instruction. So every listing marks what runs next from its frame's `next` alone, whatever its controls show.
 */
const AT_A_FULL_CAP: { readonly [K in Leg]?: (newest: LegFrame[K]) => LegFrame[K] } = {
  rxm: (newest) => ({ ...newest, next: null }),
  clif: (newest) => ({ ...newest, next: null }),
  asm: (newest) => ({ ...newest, next: null }),
}

/** `AT_A_FULL_CAP`'s frame for `leg`'s `newest` when `done` is a full cap's end, else `undefined`. */
function fullCapEnd<K extends Leg>(
  leg: K,
  done: RecordEnd | null,
  newest: LegFrame[K] | undefined,
): LegFrame[K] | undefined {
  const full = done === 'stack-full' || done === 'heap-full' || done === 'memory-full'
  return full && newest !== undefined ? AT_A_FULL_CAP[leg]?.(newest) : undefined
}

/**
 * `onReply`, the reply switch. See its own doc below for what it does; this one is only about the dependencies.
 *
 * `view` IS A THUNK, NOT A VALUE, SAME REASON AS `link-wiring.ts` AND `draw.ts`. `main.ts` declares
 * `let view: EditorView` and does not assign it until the `EditorView` construction runs, after this
 * factory is called — so a value parameter would capture `undefined` forever. `links` (`LinkWiring`)
 * and `draw`, by contrast, are real values here, not thunks: both are already-assigned by the point
 * this factory is called, unlike the `let`s `link-wiring.ts` and `draw.ts` themselves close over
 * earlier in construction.
 *
 * **THE PROGRAM'S RESULT IS STORED, NOT RENDERED HERE** (Plan 7 part 2 spec §9): `setProgram` hands it to
 * `main.ts`, and `draw()` renders it into the strip with the frame's other facts, so a frame with no reply
 * behind it, a switch of the readout among them, draws it again.
 *
 * **NO `root: HTMLElement`.** The handler does not read it — `showBanner(root, ...)` is `main.ts`'s wasm-load
 * and worker-spawn failure surface (`banner.ts`'s own doc has the split), and both of those failures
 * happen before or outside a reply ever exists. The failure surface a reply handler DOES use is
 * `showWorkerError`, reached through `setProgram`'s `error` kind and `readout.ts`, which renders it
 * into `#results`.
 *
 * Section citations here are the 5d-i design's unless they name another.
 */
export function createReplies(deps: {
  session: Session
  results: HTMLElement
  view: () => EditorView
  panes: PaneCollection
  links: LinkWiring
  trees: LambdaTrees
  /**
   * `UnseenViews`' set. Optional: a caller that never hides a view and has none a `clif-listing` could leave unseen
   * (every direct test of this module) needs none, and gets a set nothing reads.
   */
  unseen?: UnseenViews
  draw: () => void
  /**
   * Schedule a callback for the next paint — `requestAnimationFrame`, injectable so a node test can drive
   * the schedule by hand instead of waiting on a real display. Optional: the app passes none and gets the
   * real one, `player.ts`'s own dependency, for the identical reason. Used only to coalesce the redraws of
   * the replies that arrive in a stream — `scheduleDraw` below names them and says why the rest still call
   * `draw()` straight.
   */
  frame?: (cb: () => void) => void
  /** Store the program's result, or its failure, for the readout (`readout.ts`'s `ProgramResult`). */
  setProgram: (r: ProgramResult) => void
  /**
   * The page's CLIF state beside the program's legs: `loaded` takes where the `pkg-clif` load stands from each
   * `clif-load`, and `settled` tells the page's `LegSync` (`leg-sync.ts`) that the program's run has answered, so
   * that an `ensure-leg` may go. `absent` says the leg has no stepper, so that the result the page stored loses its
   * CLIF part. Optional, for `unseen`'s reason: a caller that shows no CLIF view needs none of them.
   */
  clif?: { loaded(state: 'loading' | 'ready' | 'failed'): void; settled(): void; absent(): void }
  /**
   * The page's asm state beside the program's legs: target package load state, post-compile sync settle,
   * readout cleanup when no executable stepper exists (`arm64`/error), and currently selected target.
   */
  asm?: {
    loaded(target: McTarget, state: ClifLoad, error: string | null): void
    settled(): void
    absent(): void
    target(): McTarget
    wanted?: () => boolean
  }
  /**
   * The program's LLVM IR (`llvm-ir.ts`'s `LlvmIr`): each `compiled`'s generation and whether its rxm leg can run, or 0
   * for a program that no longer compiles, where the worker's `pkg-llvm` load stands, and each `llvm` answer, which
   * every llvm view is told, or the module it holds until one comes. Optional, for `clif`'s reason.
   */
  llvm?: {
    compiled(gen: number, rxmRuns: ReadonlyMap<LegKey, boolean>): void
    loaded(state: 'loading' | 'ready' | 'failed'): void
    answered(reply: Extract<RunReply, { kind: 'llvm' }>): void
    shown(rxmKey: LegKey): LlvmShown
  }
  /**
   * The program's head reporter's `now` (`head-report.ts`), which a chunk calls when it moves the
   * oldest step a leg keeps or belongs to a run, and a `⏭` that waited on a hold as it starts: the
   * worker forgets the λ checkpoints below that step and paces a run to the head, and a background tab paints no frame
   * for the draw's report. Optional, for `clif`'s reason.
   */
  heads?: { now(read: () => readonly HeadOf[]): void }
}): {
  onReply(reply: RunReply): void
} {
  const {
    session,
    results,
    view,
    panes,
    links: linkWiring,
    trees,
    unseen = new WeakSet(),
    draw,
    frame = (cb: () => void) => void requestAnimationFrame(cb),
    setProgram,
    clif,
    asm,
    llvm,
    heads,
  } = deps

  /**
   * Tell every llvm view on the page what the store now shows for its slot's `rxmKey`, or nothing; one off the page
   * goes in `unseen`, and `draw()`'s seed tells it, as `storeAndSetProgram` leaves a view off the page.
   */
  const tellLlvm = (): void => {
    if (llvm === undefined) return
    for (const p of panes.of('llvm')) {
      const answer = llvm.shown(p.slot.rxmKey ?? DEFAULT_RXM_KEY)
      if (p.host.isConnected) (p.pane as LlvmPane).setAnswer(answer)
      else unseen.add(p.pane)
    }
  }

  /**
   * Store `compiled` under `key` and hand `tell` every `leg` view on the page binding `key`; one off it goes in
   * `unseen` instead, and `draw()` seeds it from the session when it is shown. **THE STORE AND THE FAN-OUT ARE ONE
   * CALL** because `draw()` seeds a view shown later from the session, so a program stored apart from the fan-out could
   * seed it with a program the views on the page were never told. **`tell` IS ALL A VIEW ON THE PAGE HEARS, ITS PROGRAM
   * INCLUDED**, in this one pass over the views rather than a second: this call tells no view `compiled`, so each
   * caller's `tell` pushes it, or adds the view to `unseen` for `draw()`'s seed to push.
   */
  const storeAndSetProgram = <K extends keyof LegProgram>(
    leg: K,
    key: LegKey,
    compiled: LegProgram[K] | null,
    tell: (pane: PaneView<LegFrame[K]>) => void,
  ): void => {
    session.programs.set(key, compiled)
    for (const p of panes.of(leg)) {
      if (p.slot.key !== key) continue
      // **A VIEW OFF THE PAGE IS NOT TOLD NOW** (Plan 7 part 4 spec §5.5): the session keeps what it was told,
      // above, and `draw()` seeds the view from it when its tab is next shown. Building a hidden view's δ table
      // on every compile is the cost this skips.
      if (!p.host.isConnected) {
        unseen.add(p.pane)
        continue
      }
      // A VIEW OF A LEG'S OWN KIND, WHOSE FRAMES ARE THAT LEG'S: `of` finds views by kind, and `LegOf` of a leg
      // is the leg, which `tsc` cannot follow through a generic `K`.
      tell(p.pane as PaneView<LegFrame[K]>)
    }
  }

  /**
   * What a view on the page hears when a compile gives or clears the program: `seedTm` and `seedRxm` tell
   * the machine views, and a CLIF view takes its listing.
   */
  const TELL: {
    readonly [K in keyof LegProgram]: (compiled: LegProgram[K] | null) => (pane: PaneView<LegFrame[K]>) => void
  } = {
    rxm: (compiled) => (pane) => seedRxm(pane as RxmPane, compiled),
    tm: (compiled) => (pane) => seedTm(pane as TmPane, compiled),
    // `null` FROM A COMPILE, WHICH CARRIES NO CLIF: a `clif-listing` leaves its views to `draw()`'s seed.
    clif: (compiled) => (pane) => (pane as ClifPane).setProgram(compiled),
    asm: (compiled) => (pane) => (pane as AsmPane).setProgram(compiled),
  }

  /** Store the `key` program and tell its views on the page, as `TELL` says: a compile's, or `null`. */
  const setLegProgram = <K extends keyof LegProgram>(leg: K, key: LegKey, compiled: LegProgram[K] | null): void =>
    storeAndSetProgram(leg, key, compiled, TELL[leg](compiled))

  /** `TELL`'s keys, so every leg `LegProgram` names; the cast restates them, for `LEGS`' reason (`legs.ts`). */
  const PROGRAM_LEGS = Object.keys(TELL) as (keyof LegProgram)[]

  /** `setLegProgram` for every program leg key in `session.legs` (or default key if absent), skipping `skip`. */
  const setLegPrograms = (
    programs: { readonly [K in keyof LegProgram]: LegProgram[K] | null } | null,
    skip?: ReadonlySet<LegKey>,
  ): void => {
    PROGRAM_LEGS.forEach(<K extends keyof LegProgram>(leg: K) => {
      const key = resolveLegKey(session.legs, leg)
      if (skip?.has(key)) return
      setLegProgram(leg, key, programs === null ? null : programs[leg])
    })
  }

  /**
   * Coalesce a redraw to at most one per animation frame, for the reply that arrives in a stream: every `frames` chunk,
   * whichever leg it carries, that does not end its recording, which the worker's stream engine (`streams.ts`) posts
   * once per `RECORD_CHUNK` while any leg records. It comes far more often than a display paints, and a `draw()`
   * per reply is a full, synchronous redraw the browser cannot skip, even behind a hidden tab.
   *
   * `drawPending` IS SHARED ACROSS EVERY ARM, not kept per arm: `draw()` repaints the
   * whole app from live state, whichever reply asked for it, so one pending frame already covers every reply that
   * lands before it fires — the same way one `draw()` call always has. Each reply applies its own state at once;
   * only the paint waits.
   *
   * `scheduleDraw` is what such a reply calls: the first one in a burst schedules a frame and flips the flag, and
   * every reply that lands before that frame fires is absorbed (the flag is already set, so the call is a no-op)
   * rather than scheduling a second one. When the frame fires it checks the flag again before drawing, because
   * `flushDraw` may have cleared it first — see below.
   *
   * `flushDraw` is what the reply that ends a recording calls: it clears the flag and draws right away, without waiting
   * on whatever frame is already scheduled — a hidden tab may never paint one, and a rewound leg's recording is
   * followed by no `result` reply that would paint its last frame and its end instead. Clearing the
   * flag first, rather than leaving it set, is what stops that earlier frame from drawing a second time once it fires —
   * a browser's own `requestAnimationFrame` cannot be uncalled, so the guard is the flag, not the callback.
   *
   * **EVERY OTHER ARM STILL CALLS `draw()` STRAIGHT.** Each arrives once per build, gesture or step rather than in a
   * stream, and several rely on painting in the same task: `result` flips `#results` to idle, and the readout must
   * say the same thing at the same moment; `compiled`, `no-session` and `worker-error` dispatch the source editor's
   * decorations, which must not appear half-updated beside the running focus `draw()` sets; and `lambda-tree`'s
   * `draw()` is what asks the worker for the next tree a view wants.
   */
  let drawPending = false
  const scheduleDraw = (): void => {
    if (drawPending) return
    drawPending = true
    frame(() => {
      if (!drawPending) return
      drawPending = false
      draw()
    })
  }
  const flushDraw = (): void => {
    drawPending = false
    draw()
  }
  /** The program's heads posted at once (`heads`). */
  const reportHeads = (): void => {
    heads?.now(() => headsOf(session.legs))
  }

  /**
   * One `frames` chunk applied to its leg: its frames pushed, each sized by its leg's `LEG_FRAME_BYTES`, the
   * newest replaced by its `endFrame` when it has one or else at a full cap's end by `AT_A_FULL_CAP`'s frame, its end
   * and generation set, and a draw asked for as `scheduleDraw`'s doc says. **A CHUNK OF ANOTHER EPOCH THAN THE LEG'S IS
   * DROPPED WHOLE**: it is from a recording a rewind replaced, posted before the worker took the rewind, and the page
   * emptied the ring for the rewound recording at the press.
   *
   * **AN END OF THE LEG ENDS `⏭`'S RUN AND ITS FOLLOWING** (`LegState.running`). A chunk of a run, its last
   * included, and a chunk that moves the ring's oldest step report the program's heads at once (`heads`): the worker
   * paces a run to the head the page last reported (spec §5.1).
   */
  const pushFrames = <K extends Leg>(reply: FramesReply<K>): void => {
    const existingKey = session.legs.has(reply.key) ? reply.key : (findKeyOfLeg(session.legs, reply.leg) ?? reply.key)
    const leg = session.leg<K>(existingKey)
    if (reply.epoch !== leg.epoch) return
    if (isLegHeld(leg)) {
      if (!takeHeld(reply.leg, existingKey, reply.key, reply.gen, reply.epoch)) return
    } else if (existingKey !== reply.key && (reply.leg === 'clif' || reply.leg === 'asm')) {
      // Keep page keys aligned when a worker replies under a new listing key without an active hold.
      rekeyLeg(session, panes, reply.leg, existingKey, reply.key)
    }
    leg.gen = reply.gen
    const bytes = LEG_FRAME_BYTES[reply.leg]
    const oldest = leg.hist.oldestStep
    const ran = leg.running
    for (const f of reply.frames) leg.hist.push(f, bytes(f))
    const end = reply.endFrame ?? fullCapEnd(reply.leg, reply.done, leg.hist.newest)
    if (end !== undefined) leg.hist.replaceNewest(end, bytes(end))
    leg.done = reply.done
    if (leg.running && reply.done !== null) {
      leg.running = false
      leg.hist.follow(false)
    }
    if (ran || leg.hist.oldestStep !== oldest) reportHeads()
    if (reply.done === null) scheduleDraw()
    else flushDraw()
  }

  /**
   * `compiled` as the CLIF program under `key`, which sets the leg's status, as `compiled` sets every leg's: a run that
   * carried no listing left the leg unavailable, which would hold every step control of a view shown since off, and a
   * program with no CLIF gives the leg its reason. **EVERY CLIF VIEW IS LEFT TO `draw()`'S SEED, NOT TOLD HERE**: a
   * listing lands without a compile, so a pin can stand when it does, and the seed gives the pin back after the view's
   * render, as for a view shown after compiles it missed. Told here, the view's `setProgram` would drop the pin's marks
   * with nothing to restore them.
   */
  const showClif = (key: LegKey, compiled: ClifCompiled): void => {
    session.leg<'clif'>(key).status =
      'listing' in compiled ? { available: true, reason: '' } : { available: false, reason: compiled.error }
    storeAndSetProgram('clif', key, compiled, (pane) => unseen.add(pane))
  }

  /** `showClif` for the asm program, whose views are left to the seed for the same reason. */
  const showAsm = (key: LegKey, compiled: AsmCompiled): void => {
    session.leg<'asm'>(key).status =
      compiled.kind === 'listing'
        ? { available: compiled.executable, reason: '' }
        : { available: false, reason: compiled.error }
    storeAndSetProgram('asm', key, compiled, (pane) => unseen.add(pane))
  }

  const dropHeld = (leg: LegState<unknown>): void => {
    leg.hist.clear()
    leg.done = null
    clearLegHold(leg)
    delete leg.runAfterHold
  }

  /**
   * End `⏭`'s run, the ring's following and `⏵` on a leg whose stepper is gone: the CLIF stepper threw or could not be
   * built, the asm one threw or its listing cannot run, or the machine code package failed to load. **ALL THREE AT
   * ONCE, IN THE REPLY THAT SAYS SO**, since no `done` follows it. A leg left running would hold up a link's next
   * position. A leg left playing would keep the player waking on every frame and report a playing head to the worker,
   * and a CLIF ring the throw kept would hold at its frontier, then play the frames of a listing chosen next with no
   * press: a switch within one generation keeps play on (`popHeld`).
   */
  const stepperDropped = (leg: LegState<unknown>): void => {
    leg.running = false
    leg.playing = false
    leg.hist.follow(false)
  }

  const popHeld = <K extends 'clif' | 'asm', C>(
    legKind: K,
    fromKey: LegKey,
    toKey: LegKey,
    gen: number,
    epoch: number,
    hold: { landing?: { readonly gen: number; readonly epoch: number; readonly compiled: C } } | undefined,
    clear: () => void,
    show: (key: LegKey, compiled: C) => void,
  ): boolean => {
    const landing = hold?.landing
    if (landing === undefined || landing.gen !== gen || landing.epoch !== epoch) return false
    const leg = session.leg<K>(fromKey)
    if (leg.gen !== gen) leg.playing = false
    leg.hist.clear()
    leg.done = null
    clear()
    rekeyLeg(session, panes, legKind, fromKey, toKey)
    show(toKey, landing.compiled)
    if (leg.runAfterHold) startRun(leg, toKey, session.client, null, reportHeads, gen)
    delete leg.runAfterHold
    return true
  }

  /**
   * The first chunk of `epoch` on the held CLIF or asm leg: empty the replaced recording, rekey if the listing key
   * changed, show the landing listing/program atomically, and run a queued `⏭` (`runAfterHold`) if any.
   */
  const takeHeld = (legKind: Leg, fromKey: LegKey, toKey: LegKey, gen: number, epoch: number): boolean => {
    if (legKind === 'clif') {
      const leg = session.leg<'clif'>(fromKey)
      return popHeld('clif', fromKey, toKey, gen, epoch, leg.clifHold, () => delete leg.clifHold, showClif)
    }
    if (legKind === 'asm') {
      const leg = session.leg<'asm'>(fromKey)
      return popHeld('asm', fromKey, toKey, gen, epoch, leg.asmHold, () => delete leg.asmHold, showAsm)
    }
    return false
  }

  /** `leg`'s step-0 frame from a build or `leg-ready` reply into its ring, sized as `pushFrames` sizes a chunk's. */
  const seedFirst = (key: LegKey, first: LegFrame[Leg] | null, gen: number): void => {
    if (first === null) return
    const leg = legOfKey(key)
    const state = session.leg(key)
    state.gen = gen
    state.hist.push(first as never, LEG_FRAME_BYTES[leg](first as never))
  }

  /**
   * The program's replies, applied to its legs.
   *
   * `index`/`linkable`/`link` live behind `linkWiring` — see
   * `LinkWiring`'s own doc (`link-wiring.ts`) for why the three live in one module. The `results`/`view`
   * writes below are closed over directly: they are the app's one results pane and one editor.
   */
  const onReply = (reply: RunReply): void => {
    const { legs } = session
    switch (reply.kind) {
      case 'lambda-tree':
        trees.store(reply.gen, reply.tree)
        draw()
        return
      case 'no-session':
        results.dataset.state = 'idle'
        setProgram({ kind: 'no-session', diagnostics: reply.diagnostics })
        // STALE FRAMES MUST NOT SURVIVE A BROKEN PROGRAM. A pane still showing the last good run
        // under source that does not compile is the worst of both answers.
        resetLegs(legs, new Map(), 'not compiled')
        // NOTHING TO SHOW, AND THE SESSION IS LEFT HOLDING NOTHING EITHER — one call, so a view shown
        // later, which `draw()` seeds from the session, reads what the views on the page were just told.
        setLegPrograms(null)
        llvm?.compiled(0, new Map())
        tellLlvm()
        linkWiring.setIndex(null)
        view().dispatch({ effects: [setDecline.of(null), setLink.of(null)] })
        // `draw()` calls `drawLink()` itself, after its render loop and before its readout pass.
        draw()
        // THE RUN HAS ANSWERED, so the sync may post again. With no session the worker drops an `ensure-leg`, and the
        // next run carries the listing.
        clif?.settled()
        asm?.settled()
        return
      case 'compiled': {
        const hold = recompileHoldLegs(
          session,
          reply.statuses,
          asm?.target(),
          asm?.wanted === undefined || asm.wanted(),
        )
        const heldKinds = new Set([...hold].map(legOfKey))
        // Rekey any non-held leg whose single key in `reply.statuses` differs (e.g. a stored/linked listing or encoding).
        for (const kind of LEGS) {
          const replyKeys = Object.keys(reply.statuses).filter((k) => legOfKey(k) === kind)
          const existingKey = findKeyOfLeg(legs, kind)
          if (replyKeys.length === 1 && existingKey !== undefined && !hold.has(existingKey)) {
            const nextKey = replyKeys[0] as LegKey
            if (nextKey !== existingKey && !legs.has(nextKey) && !session.programs.has(nextKey)) {
              if (kind === 'clif' || kind === 'asm') {
                rekeyLeg(session, panes, kind, existingKey, nextKey)
              } else {
                const state = legs.get(existingKey)
                if (state !== undefined) {
                  legs.delete(existingKey)
                  legs.set(nextKey, state)
                }
                const prog = session.programs.get(existingKey)
                if (prog !== undefined) {
                  session.programs.delete(existingKey)
                  session.programs.set(nextKey, prog)
                }
                if (kind === 'rxm' || kind === 'tm') {
                  for (const p of panes.of(kind)) {
                    if (p.slot.key === existingKey) p.slot.setKey(nextKey)
                  }
                }
              }
            }
          }
        }
        const statuses = new Map<LegKey, LegAvailability>()
        for (const key of legs.keys()) {
          const status = reply.statuses[key]
          if (status !== undefined) statuses.set(key, status)
        }
        for (const [key, status] of Object.entries(reply.statuses)) {
          // Do not insert a replacement key beside a held clif/asm leg; `clif-listing`/`asm-listing` and `popHeld`
          // rekey the held entry in place once its first frames arrive.
          if (!legs.has(key) && heldKinds.has(legOfKey(key))) continue
          session.ensureLeg(key)
          statuses.set(key, status)
        }
        resetLegs(legs, statuses, '', hold)
        // TM AND RXM ALONE: compile runs their machines, and the reset left λ's and clif's `null`.
        for (const [key, l] of legs) {
          const kind = legOfKey(key)
          const status = reply.statuses[key]
          if ((kind === 'tm' || kind === 'rxm') && status !== undefined && 'total_steps' in status) {
            l.total = status.total_steps
            l.totalCapped = reply.capped[key] === true
          }
        }
        // THE NEW PROGRAM'S STEP 0 GOES IN WITH THE RESET, before the one `draw()` below, so every view goes from the
        // old program's picture to the new one's in one frame: drawn from the emptied rings, it would be blank first.
        for (const [key, first] of Object.entries(reply.first)) {
          if (first !== null && !hold.has(key)) seedFirst(key, first, reply.gen)
        }
        if (reply.lambdaTree !== null) trees.seed(reply.gen, reply.lambdaTree)
        // THE ONE REPLY THAT CARRIES A MACHINE, RETAINED AS IT IS FANNED OUT.
        for (const key of [...legs.keys()]) {
          const kind = legOfKey(key)
          if (kind === 'lambda' || hold.has(key) || key in reply.programs) continue
          setLegProgram(kind, key, null)
        }
        for (const [key, compiledProg] of Object.entries(reply.programs)) {
          const kind = legOfKey(key)
          if (kind === 'lambda' || hold.has(key) || (!legs.has(key) && heldKinds.has(kind))) continue
          setLegProgram(kind, key, compiledProg as LegProgram[typeof kind] | null)
        }
        // THE OLD PROGRAM'S MODULE IS HELD, UNMARKED, if the new program's rxm leg can run, for whose module it waits.
        const rxmRuns = new Map<LegKey, boolean>()
        for (const [key, status] of Object.entries(reply.statuses)) {
          if (legOfKey(key) === 'rxm') rxmRuns.set(key, status.available)
        }
        // Standalone llvm panes have no entry in `reply.statuses`; hold them until `answerLlvm` replies.
        for (const p of panes.of('llvm')) {
          const rxmKey = p.slot.rxmKey ?? DEFAULT_RXM_KEY
          if (!rxmRuns.has(rxmKey)) rxmRuns.set(rxmKey, true)
        }
        for (const key of legs.keys()) {
          if (legOfKey(key) === 'rxm' && !rxmRuns.has(key)) rxmRuns.set(key, false)
        }
        llvm?.compiled(reply.gen, rxmRuns)
        tellLlvm()
        linkWiring.setIndex(reply.linkIndex === null ? null : new LinkIndex(reply.linkIndex))
        // `setLink.of(null)` HERE TOO, NOT ONLY `setDecline`. `linkMark` clears its own decoration on
        // `docChanged`, which covers the ordinary typing path — but an encoding chosen in a TM view (`main.ts`'s
        // `chooseEncoding`) calls `schedule` with NO document edit at all, so a `compiled` reply from
        // switching encodings can land with the `.linked` mark still painted from the PREVIOUS compile's
        // index. `link` is already cleared above; this is what makes the source pane agree. Combined
        // into one dispatch with `setDecline` so the two decorations never appear half-updated for a
        // frame.
        view().dispatch({ effects: [setDecline.of(reply.declinedSpan), setLink.of(null)] })
        draw()
        // AFTER THE RESET, which put every leg's epoch back to 0: a request posted now raises it from there, and the
        // worker has taken this run's session, so it hears the request rather than dropping it.
        clif?.settled()
        asm?.settled()
        return
      }
      case 'leg-ready': {
        const leg = session.leg(reply.key)
        if (reply.epoch < leg.epoch) return
        leg.gen = reply.gen
        leg.epoch = reply.epoch
        leg.hist.clear()
        leg.done = null
        leg.status = { available: reply.status.available, reason: reply.status.reason }
        leg.total = reply.status.total_steps
        leg.totalCapped = reply.capped
        if (reply.first !== null) seedFirst(reply.key, reply.first, reply.gen)
        setLegProgram(reply.leg, reply.key, reply.program)
        if (reply.leg === 'rxm') linkWiring.index?.setRxmOwner(reply.key, reply.owner)
        else linkWiring.index?.setTmOwner(reply.key, reply.owner)
        draw()
        return
      }
      case 'frames':
        pushFrames(reply)
        return
      case 'result': {
        results.dataset.state = 'idle'
        // During a CLIF/asm switch hold, a concurrent `result` of that generation preserves the held leg's
        // readout part until the new stepper finishes or aborts.
        const clifKey = resolveLegKey(legs, 'clif')
        const asmKey = resolveLegKey(legs, 'asm')
        const clifPartHold = legs.get(clifKey)?.clifHold?.part
        const asmPartHold = legs.get(asmKey)?.asmHold?.part
        let kept: Record<LegKey, LegResult[Leg]> = { ...reply.legs }
        // **NO LISTING, NO STEPPER THE PAGE KNOWS OF**: the view closed, or asked for another, after the worker posted
        // this part, whose rows would then stand until a later `result`, which need not come.
        if (session.programOf(clifKey) === null) kept = withoutPart(kept, 'clif')
        if (session.programOf(asmKey) === null) kept = withoutPart(kept, 'asm')
        if (clifPartHold !== undefined && clifPartHold.gen === reply.gen) {
          for (const key of Object.keys(kept)) {
            if (legOfKey(key) === 'clif') delete kept[key]
          }
          kept[clifKey] = clifPartHold.clif
        }
        if (asmPartHold !== undefined && asmPartHold.gen === reply.gen) {
          for (const key of Object.keys(kept)) {
            if (legOfKey(key) === 'asm') delete kept[key]
          }
          kept[asmKey] = asmPartHold.asm
        }
        const rxmCompiled = legs.get(resolveLegKey(legs, 'rxm'))?.total ?? null
        const { gen, pinned, curried } = reply
        setProgram({ kind: 'result', gen, legs: kept, pinned, curried, rxmCompiled })
        draw()
        return
      }
      case 'worker-error':
        // See `main.ts`'s constructor-time `worker.addEventListener('error', ...)` for the sibling
        // failure this answers: that one is a module that never loaded, this one is a session call
        // that threw after it did. Both would otherwise leave a pane on "running…" forever — but
        // unlike that one, the app itself is still alive here, so the response renders INTO `#results`
        // (`showWorkerError`, through `setProgram` and the readout) rather than replacing `#views`
        // (`showBanner`'s job is the other case; see `banner.ts`'s doc for the split).
        // `resetLegs`/`setProgram`/`setDecline`/`draw` below all run against the live nodes, which
        // nothing here replaces.
        results.dataset.state = 'idle'
        // STALE FRAMES MUST NOT SURVIVE A BROKEN PROGRAM, same as `no-session` above. `ensureTm`
        // throws by design for an unknown encoding from inside `onCompile`, before the `compiled` reply,
        // so a `worker-error` is not only a call that threw mid-record: no reply may have come for the new
        // program, and the panes still show the PREVIOUS one's frames under a message saying the app broke.
        // Either way there is no session, which is what "not compiled" means: the worker drops what threw.
        resetLegs(legs, new Map(), 'not compiled')
        // NOTHING TO SHOW AND NOTHING RETAINED, same as the `no-session` arm above.
        setLegPrograms(null)
        llvm?.compiled(0, new Map())
        tellLlvm()
        linkWiring.setIndex(null)
        view().dispatch({ effects: [setDecline.of(null), setLink.of(null)] })
        setProgram({ kind: 'error', error: new Error(reply.message) })
        draw()
        return
      // **IDEMPOTENT**: every CLIF pass says the load again, so two passes that overlap say `ready` twice.
      case 'clif-load':
        clif?.loaded(reply.state)
        draw()
        return
      case 'llvm-load':
        llvm?.loaded(reply.state)
        draw()
        return
      // ANOTHER GENERATION'S NEVER GETS HERE (`SessionClient` drops it), so an answer is the program's as it now stands.
      case 'llvm':
        if (reply.rxmOwner !== undefined) linkWiring.index?.setRxmOwner(reply.key, reply.rxmOwner)
        llvm?.answered(reply)
        tellLlvm()
        draw()
        return
      // ANOTHER GENERATION'S NEVER GETS HERE (`SessionClient` drops it). ONE OF ANOTHER EPOCH IS DROPPED: it answers a
      // request a newer one replaced, and the page emptied the leg, or held it, for the newer one as it posted it.
      case 'clif-listing': {
        const existingKey = session.legs.has(reply.key) ? reply.key : resolveLegKey(legs, 'clif')
        const leg = session.leg<'clif'>(existingKey)
        if (reply.epoch !== leg.epoch) return
        if (reply.listing !== null && reply.rxmOwner !== undefined) {
          const rxmKey = rxmKeyOf(reply.key)
          if (rxmKey !== null) linkWiring.index?.setRxmOwner(rxmKey, reply.rxmOwner)
        }
        const compiled: ClifCompiled =
          reply.listing === null ? { error: reply.error } : { listing: reply.listing, level: reply.level }
        // **A LISTING FOR A HELD RING WAITS FOR ITS FIRST FRAMES** (`ClifHold.landing`), and the ring keeps the frames
        // of the listing it replaces on the page until they come. A reason has no frames to wait for, and empties the
        // ring.
        if (reply.listing !== null && leg.clifHold !== undefined) {
          leg.clifHold.landing = { gen: reply.gen, epoch: reply.epoch, compiled }
          return
        }
        if (leg.clifHold !== undefined) dropHeld(leg)
        // Invalid-flag sentinel keys never rekey an active pane or enter session maps.
        const targetKey = rxmKeyOf(reply.key) === null ? existingKey : reply.key
        if (existingKey !== targetKey) rekeyLeg(session, panes, 'clif', existingKey, targetKey)
        showClif(targetKey, compiled)
        // **A LEG TOLD WHY IT HAS NO LISTING HAS NO STEPPER**, and a stepper dropped for what it threw as a
        // `[continue]` or a rewind began is followed by no `result` to say so: the readout would keep its rows beside
        // the view's reason.
        if (reply.listing === null) {
          stepperDropped(leg)
          clif?.absent()
        }
        draw()
        return
      }
      case 'asm-load': {
        asm?.loaded(reply.target, reply.state, reply.error ?? null)
        const asmKey = resolveLegKey(legs, 'asm')
        const leg = session.leg<'asm'>(asmKey)
        const forActiveTarget = asm === undefined || asm.target() === reply.target
        if (reply.state === 'failed' && forActiveTarget) {
          // Drop any held recording or stale program for the active target so the Retry notice replaces them
          // and the readout drops stale asm results.
          if (leg.asmHold !== undefined || session.programOf<'asm'>(asmKey) !== null) {
            dropHeld(leg)
            stepperDropped(leg)
            if (leg.status.available) leg.status = { available: false, reason: '' }
            setLegProgram('asm', asmKey, null)
          }
          asm?.absent()
        }
        if (forActiveTarget) {
          for (const p of panes.of('asm')) {
            if (!p.host.isConnected) unseen.add(p.pane)
            else (p.pane as AsmPane).setLoad(reply.state, reply.error ?? null)
          }
        }
        draw()
        return
      }
      case 'asm-listing': {
        const existingKey = session.legs.has(reply.key) ? reply.key : resolveLegKey(legs, 'asm')
        const leg = session.leg<'asm'>(existingKey)
        if (reply.epoch !== leg.epoch) return
        if (reply.listing !== null && reply.rxmOwner !== undefined) {
          const rxmKey = rxmKeyOf(reply.key)
          if (rxmKey !== null) linkWiring.index?.setRxmOwner(rxmKey, reply.rxmOwner)
        }
        const compiled: AsmCompiled =
          reply.listing === null
            ? { kind: 'error', error: reply.error, config: reply.config }
            : { kind: 'listing', listing: reply.listing, config: reply.config, executable: reply.executable }
        if (reply.executable && leg.asmHold !== undefined) {
          leg.asmHold.landing = { gen: reply.gen, epoch: reply.epoch, compiled }
          return
        }
        if (leg.asmHold !== undefined || !reply.executable) dropHeld(leg)
        // Invalid-flag sentinel keys never rekey an active pane or enter session maps.
        const targetKey = rxmKeyOf(reply.key) === null ? existingKey : reply.key
        if (existingKey !== targetKey) rekeyLeg(session, panes, 'asm', existingKey, targetKey)
        showAsm(targetKey, compiled)
        if (!reply.executable) {
          stepperDropped(leg)
          asm?.absent()
        }
        draw()
        return
      }
      default:
        unhandled(reply)
    }
  }
  return { onReply }
}

function findKeyOfLeg(legs: SessionLegs, leg: Leg): LegKey | undefined {
  for (const key of legs.keys()) {
    if (legOfKey(key) === leg) return key
  }
  return undefined
}

function resolveLegKey(legs: SessionLegs, leg: Leg): LegKey {
  return findKeyOfLeg(legs, leg) ?? defaultLegKey(leg)
}

/**
 * The key a `compiled` reply compiled the TM leg under, or `undefined` for a program with none. **READ OFF THE
 * STATUSES**, which name every leg compiled: a declined one has no program, and a reply may carry no link index. With
 * two TM legs it answers the one the `compile` asked for first, whichever the page's TM views show.
 */
export function compiledTmKeyOf({ statuses }: Extract<RunReply, { kind: 'compiled' }>): LegKey | undefined {
  return Object.keys(statuses).find((key) => legOfKey(key) === 'tm')
}

function statusOfLeg(
  statuses: Extract<RunReply, { kind: 'compiled' }>['statuses'],
  leg: Leg,
): LegAvailability | undefined {
  for (const [key, status] of Object.entries(statuses)) {
    if (legOfKey(key) === leg) return status
  }
  return undefined
}

function recompileHoldLegs(
  session: Session,
  statuses: Extract<RunReply, { kind: 'compiled' }>['statuses'],
  asmTarget: McTarget | undefined,
  asmWanted = true,
): Set<LegKey> {
  const hold = new Set<LegKey>()
  const clifKey = resolveLegKey(session.legs, 'clif')
  const clifProg = session.programOf<'clif'>(clifKey)
  const clifLeg = session.legs.get(clifKey)
  const clifStatus = statuses[clifKey] ?? statusOfLeg(statuses, 'clif')
  if (
    clifStatus?.available === true &&
    clifProg !== null &&
    'listing' in clifProg &&
    clifLeg !== undefined &&
    clifLeg.hist.length > 0
  ) {
    hold.add(clifKey)
  }
  const asmKey = resolveLegKey(session.legs, 'asm')
  const asmProg = session.programOf<'asm'>(asmKey)
  const asmLeg = session.legs.get(asmKey)
  const asmStatus = statuses[asmKey] ?? statusOfLeg(statuses, 'asm')
  const rxmStatus = statuses[rxmKeyOf(asmKey) ?? DEFAULT_RXM_KEY] ?? statusOfLeg(statuses, 'rxm')
  if (asmProg !== null && asmProg.kind === 'listing') {
    const holdExec =
      asmProg.executable &&
      asmStatus?.available === true &&
      asmLeg !== undefined &&
      asmLeg.hist.length > 0 &&
      (asmTarget === undefined || asmTarget === asmProg.config.target)
    const holdArm64 =
      asmWanted &&
      !asmProg.executable &&
      asmProg.config.target === 'arm64' &&
      rxmStatus?.available === true &&
      asmTarget === asmProg.config.target
    if (holdExec || holdArm64) hold.add(asmKey)
  }
  return hold
}
