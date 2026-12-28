import type { EditorView } from '@codemirror/view'
import type { AsmPane } from './asm-pane'
import type { AsmCompiled } from './asm-view'
import type { ClifPane } from './clif-pane'
import { asmTargetOfKey, DEFAULT_RXM_KEY, type LegKey, legOfKey, rxmKeyOf } from './flag-keys'
import { type HeadOf, headsOf } from './head-report'
import { setDecline, setLink } from './highlight'
import type { LambdaTrees } from './lambda-trees'
import { unhandled } from './legs'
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
import { asmListingOnly, LEG_FRAME_BYTES } from './protocol'
import { type ProgramResult, withKeptParts } from './readout'
import { withoutPart } from './results'
import type { RxmPane } from './rxm-pane'
import { seedRxm } from './rxm-seed'
import { clearLegHold, emptyRing, isLegHeld, type LegState, type PaneView, resetLegs, type Session } from './sessions'
import type { TmPane } from './tm-pane'
import { seedTm } from './tm-seed'
import type { ViewLegs } from './view-legs'

/**
 * Views `draw()` seeds from the session, and removes, when it next draws them on the page: those a compile reached
 * while they were off the page, which `storeAndSetProgram` and, for every TM view, `setLegPrograms` add, every CLIF
 * view when a CLIF listing lands, and every view on a run when its `leg-ready` does. Over every program leg's views, so
 * a view is put in without a cast and seeded because it is in the set, whatever its leg.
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
   * `UnseenViews`' set. Optional: a caller that hides no view and hears no `leg-ready` and no listing, each of which
   * leaves its views to the seed, needs none, and gets a set nothing reads.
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
  /** The result as last stored, which `dropPart` takes a run's part out of. */
  program: () => ProgramResult | null
  /**
   * The runs the results line has an entry for (`view-legs.ts`), whose parts a `result` that does not count them keeps.
   * Optional, for `unseen`'s reason.
   */
  entries?: ViewLegs['entries']
  /**
   * Takes where the `pkg-clif` load stands from each `clif-load`. Optional, for `unseen`'s reason: a caller that shows
   * no CLIF view needs none.
   */
  clif?: { loaded(state: 'loading' | 'ready' | 'failed'): void }
  /**
   * The page's asm state beside the program's legs: each target's package load, and the runs that the asm views on
   * screen are to show, none while there is no such view to hold a listing for across a recompile. **A VIEW MAY STILL
   * SHOW ANOTHER**, the run it waits to leave.
   */
  asm?: {
    loaded(target: McTarget, state: ClifLoad, error: string | null): void
    wanted?: () => ReadonlySet<LegKey>
  }
  /**
   * The program's LLVM IR (`llvm-ir.ts`'s `LlvmIr`): each `compiled`'s generation and whether its rxm leg can run, or 0
   * for a program that no longer compiles, where the worker's `pkg-llvm` load stands, and each `llvm` answer, which the
   * llvm views of its own run are told, or the module they hold until one comes. Optional, for `clif`'s reason.
   */
  llvm?: {
    compiled(gen: number, rxmRuns: ReadonlyMap<LegKey, boolean>): void
    loaded(state: 'loading' | 'ready' | 'failed'): void
    answered(reply: Extract<RunReply, { kind: 'llvm' }>): void
    shown(rxmKey: LegKey): LlvmShown
  }
  /**
   * The program's head reporter's `now` (`head-report.ts`), which a chunk calls when it moves the oldest step a leg
   * keeps or belongs to a run: the worker forgets the λ checkpoints below that step and paces a run to the head, and a
   * background tab paints no frame for the draw's report. Optional, for `clif`'s reason.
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
    program,
    entries = () => [],
    clif,
    asm,
    llvm,
    heads,
  } = deps

  /**
   * Tell every llvm view on the page, or `key`'s alone, what the store now shows for its slot's `rxmKey`, or nothing;
   * one off the page goes in `unseen`, and `draw()`'s seed tells it, as `storeAndSetProgram` leaves a view off the
   * page. **A MODULE IS TOLD TO ITS OWN RUN'S VIEWS ALONE**: told again that it has none, a view drops its pin.
   */
  const tellLlvm = (key?: LegKey): void => {
    if (llvm === undefined) return
    for (const p of panes.of('llvm')) {
      const rxmKey = p.slot.rxmKey ?? DEFAULT_RXM_KEY
      if (key !== undefined && rxmKey !== key) continue
      const answer = llvm.shown(rxmKey)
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
      // **A VIEW OFF THE PAGE IS NOT TOLD THE NEW PROGRAM NOW** (Plan 7 part 4 spec §5.5): the session keeps it,
      // above, and `draw()` seeds the view from it when its tab is next shown. Building a hidden view's δ table
      // on every compile is the cost this skips. `setLegPrograms` empties a TM one, which builds nothing.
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

  /**
   * Give every leg the page holds its program out of `compiled`, or none for `null`; those in `hold` keep theirs. **THE
   * VIEWS ON THE PAGE OF A LEG THE COMPILE DID NOT ASK FOR ARE LEFT TO `draw()`'S SEED**: they go to another leg before
   * it (`view-legs.ts`), and emptied here they would lose their scroll and a control's focus on the way.
   */
  const setLegPrograms = (
    compiled: Pick<Extract<RunReply, { kind: 'compiled' }>, 'programs' | 'statuses'> | null,
    hold?: ReadonlySet<LegKey>,
  ): void => {
    for (const key of session.legs.keys()) {
      const leg = legOfKey(key)
      if (leg === 'lambda' || hold?.has(key)) continue
      if (compiled !== null && !(key in compiled.statuses)) {
        storeAndSetProgram(leg, key, null, (pane) => unseen.add(pane))
        continue
      }
      setLegProgram(leg, key, (compiled?.programs[key] ?? null) as LegProgram[typeof leg] | null)
    }
    // A TM VIEW OFF THE PAGE LETS ITS OLD MACHINE GO: `draw()`'s seed tells the view its program before it is next
    // drawn, so nothing would read that machine, and a unary or binary one can be most of the page's heap. A parked
    // view can be on a run the session has dropped, which no key above reaches.
    for (const p of panes.of('tm')) {
      if (p.host.isConnected) continue
      seedTm(p.pane as TmPane, null)
      unseen.add(p.pane)
    }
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
    if (!session.legs.has(reply.key)) return
    const leg = session.leg<K>(reply.key)
    if (reply.epoch !== leg.epoch) return
    if (isLegHeld(leg) && !takeHeld(reply.leg, reply.key, reply.gen, reply.epoch)) return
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
    emptyRing(leg)
    leg.done = null
    clearLegHold(leg)
    leg.pressedAhead.clear()
  }

  /**
   * End `⏭`'s run, the ring's following and `⏵` on a leg whose stepper is gone: the CLIF stepper threw or could not be
   * built, the asm one threw or its listing cannot run, or the machine code package failed to load. **ALL THREE AT
   * ONCE, IN THE REPLY THAT SAYS SO**, since no `done` follows it. A leg left running would hold up a link's next
   * position. A leg left playing would keep the player waking on every frame and report a playing head to the worker,
   * and a listing chosen next would play with no press, since play goes with the view (`view-legs.ts`).
   */
  const stepperDropped = (leg: LegState<unknown>): void => {
    leg.running = false
    leg.playing = false
    leg.hist.follow(false)
  }

  /** Take `key`'s part out of the stored result, since no `result` need follow its stepper's end. */
  const dropPart = (key: LegKey): void => {
    const r = program()
    if (r !== null) setProgram(withoutPart(r, key))
  }

  const popHeld = <C>(
    key: LegKey,
    gen: number,
    epoch: number,
    hold: { landing?: { readonly gen: number; readonly epoch: number; readonly compiled: C } } | undefined,
    clear: () => void,
    show: (key: LegKey, compiled: C) => void,
  ): boolean => {
    const landing = hold?.landing
    if (landing === undefined || landing.gen !== gen || landing.epoch !== epoch) return false
    const leg = session.leg(key)
    if (leg.gen !== gen) leg.playing = false
    emptyRing(leg)
    leg.done = null
    clear()
    show(key, landing.compiled)
    return true
  }

  /** The first chunk of `epoch` on the held CLIF or asm leg: show what landed for it. */
  const takeHeld = (legKind: Leg, key: LegKey, gen: number, epoch: number): boolean => {
    if (legKind === 'clif') {
      const leg = session.leg<'clif'>(key)
      return popHeld(key, gen, epoch, leg.clifHold, () => delete leg.clifHold, showClif)
    }
    if (legKind === 'asm') {
      const leg = session.leg<'asm'>(key)
      return popHeld(key, gen, epoch, leg.asmHold, () => delete leg.asmHold, showAsm)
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
   * The program's replies, applied to its legs. **ONE FOR A LEG THE PAGE DOES NOT HOLD IS IGNORED**: the worker posted
   * it before it heard the leg was dropped.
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
        return
      case 'compiled': {
        const hold = recompileHoldLegs(session, reply.statuses, asm?.wanted?.().size !== 0)
        resetLegs(legs, new Map(Object.entries(reply.statuses)), '', hold)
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
          if (first !== null && legs.has(key) && !hold.has(key)) seedFirst(key, first, reply.gen)
        }
        if (reply.lambdaTree !== null) trees.seed(reply.gen, reply.lambdaTree)
        // THE ONE REPLY THAT CARRIES EVERY MACHINE, RETAINED AS IT IS FANNED OUT.
        setLegPrograms(reply, hold)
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
        // `setLink.of(null)` HERE TOO, NOT ONLY `setDecline`. `linkMark` clears its own decoration when
        // the text is edited, which covers the ordinary typing path — but a program put in over the same text at other
        // flags or another currying (`main.ts`'s `replaceProgram`) compiles with NO change of text, so its `compiled`
        // reply can land with the `.linked` mark still painted from the PREVIOUS compile's index. `link` is already
        // cleared above; this is what makes the source pane agree. Combined into one dispatch with `setDecline` so the
        // two decorations never appear half-updated for a frame.
        view().dispatch({ effects: [setDecline.of(reply.declinedSpan), setLink.of(null)] })
        draw()
        return
      }
      case 'leg-ready': {
        if (!legs.has(reply.key)) return
        const leg = session.leg(reply.key)
        if (reply.epoch < leg.epoch) return
        leg.gen = reply.gen
        leg.epoch = reply.epoch
        emptyRing(leg)
        leg.done = null
        leg.status = { available: reply.status.available, reason: reply.status.reason }
        leg.total = reply.status.total_steps
        leg.totalCapped = reply.capped
        if (reply.first !== null) seedFirst(reply.key, reply.first, reply.gen)
        // LEFT TO `draw()`'S SEED, for `showClif`'s reason: a view put back can be on the run before it answers. An
        // llvm view, whose rows are its rxm run's, had none to mark for a pin until this owner column.
        storeAndSetProgram(reply.leg, reply.key, reply.program, (pane) => unseen.add(pane))
        for (const p of panes.of('llvm')) if (p.slot.rxmKey === reply.key) unseen.add(p.pane)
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
        const parts: Record<LegKey, LegResult[Leg]> = {}
        for (const [key, part] of Object.entries(reply.legs)) {
          if (!legs.has(key)) continue
          const kind = legOfKey(key)
          // **NO LISTING, NO STEPPER THE PAGE KNOWS OF**: the view closed after the worker posted this part, whose rows
          // would then stand until a later `result`, which need not come.
          if ((kind === 'clif' || kind === 'asm') && session.programOf(key) === null) continue
          parts[key] = part
        }
        const rxmCompiled: Record<LegKey, number | null> = {}
        for (const [key, leg] of legs) if (legOfKey(key) === 'rxm') rxmCompiled[key] = leg.total
        const { gen, curried } = reply
        setProgram(withKeptParts(program(), { kind: 'result', gen, legs: parts, curried, rxmCompiled }, entries))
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
        // STALE FRAMES MUST NOT SURVIVE A BROKEN PROGRAM, same as `no-session` above: a call can throw before the
        // `compiled` reply, with the PREVIOUS program's frames still in the panes. "not compiled" is so either way:
        // the worker drops a session that threw.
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
        if (!legs.has(reply.key)) return
        if (reply.rxmOwner !== undefined) linkWiring.index?.setRxmOwner(reply.key, reply.rxmOwner)
        llvm?.answered(reply)
        tellLlvm(reply.key)
        draw()
        return
      // ANOTHER GENERATION'S NEVER GETS HERE (`SessionClient` drops it). ONE OF ANOTHER EPOCH IS DROPPED: it answers a
      // request a newer one replaced, and the page emptied the leg, or held it, for the newer one as it posted it.
      case 'clif-listing': {
        if (!legs.has(reply.key)) return
        const leg = session.leg<'clif'>(reply.key)
        if (reply.epoch !== leg.epoch) return
        if (reply.rxmOwner !== undefined) {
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
        showClif(reply.key, compiled)
        // **A LEG TOLD WHY IT HAS NO LISTING HAS NO STEPPER**, and a stepper dropped for what it threw as a
        // `[continue]` or a rewind began is followed by no `result` to say so: the readout would keep its rows beside
        // the view's reason.
        if (reply.listing === null) {
          stepperDropped(leg)
          dropPart(reply.key)
        }
        draw()
        return
      }
      case 'asm-load': {
        asm?.loaded(reply.target, reply.state, reply.error ?? null)
        if (reply.state === 'failed') {
          const wanted = asm?.wanted?.() ?? new Set<LegKey>()
          for (const key of legs.keys()) {
            // A run that every view of it is to leave keeps what they show: the failure is not of one they are to show.
            if (asmTargetOfKey(key) !== reply.target || (wanted.size > 0 && !wanted.has(key))) continue
            const leg = session.leg<'asm'>(key)
            // So that the Retry notice replaces what the target's views show, and the readout drops its rows.
            if (leg.asmHold !== undefined || session.programOf<'asm'>(key) !== null) {
              dropHeld(leg)
              stepperDropped(leg)
              if (leg.status.available) leg.status = { available: false, reason: '' }
              setLegProgram('asm', key, null)
            }
            dropPart(key)
          }
        }
        // Each asm view reads how the load of its own target stands as it is drawn.
        draw()
        return
      }
      case 'asm-listing': {
        if (!legs.has(reply.key)) return
        const leg = session.leg<'asm'>(reply.key)
        if (reply.epoch !== leg.epoch) return
        if (reply.rxmOwner !== undefined) {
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
        showAsm(reply.key, compiled)
        if (!reply.executable) {
          stepperDropped(leg)
          dropPart(reply.key)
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

/**
 * The CLIF and asm legs that keep what they show across the recompile `statuses` came with: those with frames of a run
 * the new program has too, and an arm64 listing, which has none, while an asm view is there to show it. **EACH BY ITS
 * OWN STATUS**: `compiled` has one for the rxm key behind a leg only where an rxm view wants the same flags.
 */
function recompileHoldLegs(
  session: Session,
  statuses: Extract<RunReply, { kind: 'compiled' }>['statuses'],
  asmWanted: boolean,
): Set<LegKey> {
  const hold = new Set<LegKey>()
  for (const [key, leg] of session.legs) {
    const kind = legOfKey(key)
    const status = statuses[key]
    if (status === undefined) continue
    if (kind === 'clif') {
      const program = session.programOf<'clif'>(key)
      if (status.available && program !== null && 'listing' in program && leg.hist.length > 0) hold.add(key)
    }
    if (kind === 'asm') {
      const program = session.programOf<'asm'>(key)
      if (program === null || program.kind !== 'listing') continue
      const holdExec = program.executable && status.available && leg.hist.length > 0
      const holdArm64 = asmWanted && !program.executable && program.config.target === 'arm64' && asmListingOnly(status)
      if (holdExec || holdArm64) hold.add(key)
    }
  }
  return hold
}
