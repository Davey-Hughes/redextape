import { DEFAULT_ASM_CONFIG } from './asm-view'
import { type ControlState, controlState } from './controls'
import {
  DEFAULT_LLVM_KEY,
  DEFAULT_RXM_KEY,
  defaultAsmKey,
  defaultClifKey,
  defaultTmKey,
  LAMBDA_KEY,
  type LegKey,
  legOfKey,
  rxmKeyOf,
  SYMBOLIC,
} from './flag-keys'
import { everyFrame, History, type Stops } from './history'
import { isStepperLeg } from './legs'
import type { SplitChoices } from './pane-chrome'
import type { Leg, LegFrame, LegProgram, RecordEnd, StepperLeg } from './protocol'
import { HISTORY_BYTES, lookahead } from './protocol'
import type { SessionClient } from './session-client'

/**
 * One leg's live state on this side of the boundary: its history, how recording ended, and what the
 * worker said about it at compile time.
 */
export type LegState<T> = {
  hist: History<T>
  /**
   * The history the leg was last asked for with (`legBudget`), which the worker's books for that recording have.
   * **`hist` TAKES IT AS IT IS EMPTIED** (`emptyRing`), and keeps to its own until then: its frames are of the
   * recording before.
   */
  budget: number
  status: { available: boolean; reason: string }
  done: RecordEnd | null
  /**
   * Whether the play button is on for this leg — `player.ts`'s flag, which the player follows. Among those that clear
   * it, `resetLegs` does as a compile answers or a worker errs, and `replies.ts` does as a reply drops the leg's stepper.
   * **THE RUN'S, AS ITS STEP IS, AND SO EVERY VIEW'S THAT SHOWS IT**: `⏵` pressed in a view that is to leave this run
   * plays it in each of them, and one that stays on it plays on after that view has gone to its own.
   */
  playing: boolean
  /**
   * The slot of the view that started the play, whose stops it steps by, in every view that shows the run and after that
   * one is closed. **IT COUNTS ONLY WHILE `playing` IS ON**, and what ends the play leaves it.
   */
  playedBy?: PaneSlot<Leg>
  /**
   * Whether a view on the page binds this leg: `draw()` writes it for every leg before it reports
   * the heads (`head-report.ts`). A view off the page, such as one on a Stage tab not selected, does not count, though
   * it keeps its leg alive.
   */
  shown: boolean
  /**
   * Which of the leg's recordings since its build, which set it to 0 (`resetLegs`), the page takes frames of: a rewind
   * raises it, and so do a run dropped and one asked for again (`view-legs.ts`). Frames carrying another epoch are from a
   * recording one of those replaced, and the requests for the leg carry this one (the `rewind` request, in
   * `protocol.ts`'s `RunRequest`).
   */
  epoch: number
  /**
   * The generation of the frames the ring holds, which `replies.ts` sets from each reply that puts frames in it (a
   * chunk's, in `pushFrames`, and a build reply's step 0, in `seedFirst`); 0 on a leg no frames have reached. Until its
   * own first frames, a leg `view-legs.ts` asks for has that of the leg it stands in for: the one dropped, or the one on
   * screen. While it is the client's generation the worker holds their recording, which `transport.ts`'s `restart` needs
   * before it asks for a rewind (hidden-recording spec §6).
   */
  gen: number
  /**
   * The step a shared link's position is taking this leg to, while the frames have not reached it — Plan 7 part 6a
   * spec §5.4: set and spent by `share-positions.ts`'s `LinkPositions`; dropped at a recompile by `resetLegs`; read by
   * the step line; and taken away by a gesture on the leg's step controls (`transport.ts`'s `taken`). Absent on every
   * leg no link is taking anywhere.
   */
  pending?: number
  /** A stepper leg's hold while it waits for a recording. Absent on every other leg, and on a stepper leg at other times. */
  hold?: LegHold
  /**
   * Whether `⏭`'s run goes on, the ring following its newest frame: set by `startRun` as it posts the `run`, and
   * cleared as `transport.ts` or `view-legs.ts` posts the `stop`, at a rewind or a reset, when a frames reply ends the
   * leg (`replies.ts`'s `pushFrames`) or a stepper leg's listing reply says it has none, and when a link's run reaches
   * its step (`share-positions.ts`). **THE PAGE'S OWN FLAG, NOT READ OFF THE REPLIES**: a reply posted before the
   * worker took a `run` or a `stop` says what was true then (hidden-recording plan call P1).
   */
  running: boolean
  /**
   * The last of `⏵` and `⏭` pressed in each view that is to leave this run, by its slot: for the run that view goes to,
   * or for this one if it stays (`view-legs.ts`). **EACH VIEW'S OWN, SINCE ANOTHER MAY LEAVE THIS RUN FOR A THIRD**,
   * which no one pressed either for. A reset drops them all, and so does an asm listing that cannot run.
   *
   * `⏭` waits, its button on in the view it was pressed in alone (`toEndAhead`), and a second press or a step gesture
   * there drops it. **NO `⏭` ON A HELD LEG**: its ring is empty, where `⏭` is off, or of a program since replaced.
   *
   * `⏵` plays this run meanwhile, and **COUNTS ONLY WHILE `playing` IS ON**: whatever ends that play takes it back, in
   * whichever view. One pressed where the run had nothing left to play (`PressAhead.atEnd`) outlasts the play, which
   * ends at once, until a gesture that stops `⏵`, or the next play, takes it back.
   */
  readonly pressedAhead: Map<PaneSlot<Leg>, PressAhead>
  /**
   * The run's length as compile found it, for the step line (`LegView.total`), or for a run compile's cap stopped, the
   * step it stopped at: set by the `compiled` arm (`replies.ts`) and cleared by `resetLegs` alone, since a rewind
   * records the same run again.
   */
  total: number | null
  /** Whether compile's run stopped at a cap at `total`, which a raised cap carries past (`compiled.capped`). */
  totalCapped: boolean
}

/**
 * A press for the run its view goes to (`LegState.pressedAhead`). `nth` counts the page's from 1, to tell the last.
 * `atEnd` says it was made on the last step of a run that records no further, so it can only be for the new run.
 */
export type PressAhead = { readonly button: '⏵' | '⏭'; readonly nth: number; readonly atEnd?: boolean }

/**
 * A stepper leg that waits for a recording: across an edit, with the last program's ring, end and listing
 * (`resetLegs`), or, a clif or llvm leg alone, asked for beside the program on screen, with a ring that is empty or
 * still that program's (`view-legs.ts`). **ALL THREE STAY AS THEY ARE UNTIL THE RECORDING'S FIRST FRAMES COME**, which
 * `replies.ts` shows with the listing that came for them, or until a listing that says the leg has none. Every reset and
 * rewind of the leg drops the hold. An arm64 asm listing, which has no frames, is held until the next one comes.
 *
 * `landing` is the listing that came for the recording awaited, and `rewinding` whether the step line says step 0.
 */
export type LegHold = {
  landing?: { readonly gen: number; readonly epoch: number; readonly compiled: LegProgram[StepperLeg] }
  readonly rewinding: boolean
}

/** Canonical default `LegKey` for `leg` at `-O0` and default view settings. */
export function defaultLegKey(leg: Leg): LegKey {
  switch (leg) {
    case 'lambda':
      return LAMBDA_KEY
    case 'rxm':
      return DEFAULT_RXM_KEY
    case 'tm':
      return defaultTmKey(SYMBOLIC, null)
    case 'clif':
      return defaultClifKey('as-built')
    case 'asm':
      return defaultAsmKey(DEFAULT_ASM_CONFIG)
    case 'llvm':
      return DEFAULT_LLVM_KEY
  }
}

/**
 * Live leg states keyed by canonical `LegKey`, allowing distinct flag sets of one leg kind to coexist.
 *
 * **A STATE READ OUT OF THIS MAP HAS LOST ITS LEG'S FRAME TYPE, AND `Session.leg` CLAIMS IT BACK WITH A CAST.**
 * `History<T>`'s methods make `LegState` invariant in `T`, so a `LegState<LegFrame[Leg]>` is not a
 * `LegState<LegFrame[K]>`, which is what a renderer parameterised by its frame type needs, and a `LegKey` is a string
 * that carries no `K`. The claim holds because each state is built for the leg its key names.
 */
export type SessionLegs = Map<LegKey, LegState<LegFrame[Leg]>>

/**
 * The program's one session: the keyed legs it records into, each leg key's last compiled program, and the client that
 * talks to its worker. `main.ts` builds it before any view, and nothing replaces it.
 */
export type Session = {
  readonly client: SessionClient
  readonly legs: SessionLegs
  /**
   * Each leg key's program as the views were last told it: none at construction, and `null` or no entry, which
   * `programOf` answers alike, for a leg that is unavailable.
   *
   * **IT EXISTS BECAUSE A VIEW CAN BE CREATED AT ANY TIME AND A REPLY ARRIVES ONCE.** A view built after the reply
   * that told the others is seeded from here (`pane-host.ts`'s `SEED`, which `draw.ts` uses for one shown after a
   * compile it missed). Without it, a view built by a split, a pick or a layout restore would show no program until
   * something recompiled.
   *
   * Kept here rather than on the leg's `LegState`, because a program is not a frame: it is set as its leg is built and
   * does not change as the head moves.
   *
   * **WRITTEN WHEREVER THE VIEWS ARE TOLD, WHICH IS WHY IT CANNOT GO STALE.** `replies.ts` stores and fans out in one
   * call, so every arm that clears the views (`no-session`, `worker-error`) or replaces their program (`compiled`)
   * leaves this holding what a view on screen shows. A retention that only ever grew would seed a
   * view created during an outage with a program no other view is displaying.
   */
  programs: Map<LegKey, LegProgram[keyof LegProgram] | null>
  /** Return the leg state for `key`, creating an unavailable ring if absent. Throws for malformed keys. */
  leg<K extends Leg>(key: LegKey): LegState<LegFrame[K]>
  /** Ensure `key` exists in `legs` and return its state. Throws for malformed keys. */
  ensureLeg(key: LegKey): LegState<LegFrame[Leg]>
  /**
   * Remove `key` from `legs` and `programs`, and stop its leg's play and run: `player.ts` holds a playing leg by
   * reference and lets it go only once `playing` is false, and no reset reaches a leg out of `legs`.
   */
  dropLeg(key: LegKey): void
  /** Return the retained program for `key`, or `null` when absent. */
  programOf<K extends keyof LegProgram>(key: LegKey): LegProgram[K] | null
}

/** Build a `Session` backed by `Map` storage; methods read `this.legs`/`this.programs` so shallow copies keep working. */
export function createSession(
  client: SessionClient,
  opts: {
    readonly bytes?: number
    readonly legs?: Iterable<readonly [LegKey, LegState<LegFrame[Leg]>]>
    readonly programs?: Iterable<readonly [LegKey, LegProgram[keyof LegProgram] | null]>
  } = {},
): Session {
  const bytes = opts.bytes ?? HISTORY_BYTES
  return {
    client,
    legs: new Map(opts.legs),
    programs: new Map(opts.programs),
    ensureLeg(key: LegKey): LegState<LegFrame[Leg]> {
      const existing = this.legs.get(key)
      if (existing !== undefined) return existing
      const created = freshLeg(legOfKey(key), bytes, { available: false, reason: '' }) as LegState<LegFrame[Leg]>
      this.legs.set(key, created)
      return created
    },
    leg<K extends Leg>(key: LegKey): LegState<LegFrame[K]> {
      return this.ensureLeg(key) as unknown as LegState<LegFrame[K]>
    },
    dropLeg(key: LegKey): void {
      const leg = this.legs.get(key)
      if (leg !== undefined) {
        leg.playing = false
        leg.running = false
      }
      this.legs.delete(key)
      this.programs.delete(key)
    },
    programOf<K extends keyof LegProgram>(key: LegKey): LegProgram[K] | null {
      return (this.programs.get(key) ?? null) as LegProgram[K] | null
    },
  }
}

/**
 * Clear every leg in `legs`, and set each one's compile-time status from `statuses`.
 *
 * `reason` is what a leg's control strip reads (`controls.ts`'s `controlState` returns it straight as `stepText` while
 * `!available`) when `statuses` has no entry for the leg key, i.e. when no leg compiled at all. 5a design §6's error
 * table says the panes "read 'not compiled'" for that case; an empty `reason` would leave them reading nothing.
 *
 * TAKES `SessionLegs` RATHER THAN THE WHOLE `Session`, because a reset is exactly a statement about legs — it never
 * touches the client. **OF EACH STATUS IT READS `available` AND `reason` ALONE**, so a caller passes whatever status
 * its reply carries without fabricating fields this function never asks for.
 *
 * Stepper legs named in `hold` retain their old frames, end, and status until replacement frames land. `slots` are those
 * on screen, by whose stops the head of such a leg goes back to one (`backToStop`).
 */
export function resetLegs(
  legs: SessionLegs,
  statuses: ReadonlyMap<LegKey, LegAvailability | null>,
  reason = '',
  hold?: ReadonlySet<LegKey>,
  slots: readonly PaneSlot<Leg>[] = [],
): void {
  for (const [key, leg] of legs) {
    const heldBack = leg.running || leg.hist.stepOwed
    leg.playing = false
    leg.running = false
    leg.pressedAhead.clear()
    // On every leg, where `LinkPositions` knows only the runs its link has a step of.
    delete leg.pending
    leg.epoch = 0
    leg.total = null
    leg.totalCapped = false
    clearLegHold(leg)
    if (isStepperLeg(legOfKey(key)) && hold?.has(key)) {
      // Keep old frames, end, and status until the replacement listing and frames land.
      leg.hist.follow(false)
      if (heldBack) for (const slot of slots) if (slot.key === key) backToStop(leg, slot)
      leg.hold = { rewinding: false }
      continue
    }
    emptyRing(leg)
    leg.done = null
    const status = statuses.get(key)
    leg.status = { available: status?.available ?? false, reason: status?.reason ?? reason }
  }
}

/**
 * Empty `leg`'s ring, which takes the leg's budget. **THE PAGE EMPTIES A RING HERE ALONE**: `History.clear` by itself
 * would leave it the budget of the recording before.
 */
export function emptyRing(leg: LegState<unknown>): void {
  leg.hist.clear(leg.budget)
}

/** Whether `leg` is held (`LegHold`). */
export function isLegHeld(leg: LegState<unknown>): boolean {
  return leg.hold !== undefined
}

/** Whether `⏭` waits in `slot`'s view, which shows `leg` (`LegState.pressedAhead`). */
export function toEndAhead(leg: LegState<unknown>, slot: PaneSlot<Leg>): boolean {
  return leg.pressedAhead.get(slot)?.button === '⏭'
}

/** Drop `leg`'s hold, if it has one. */
export function clearLegHold(leg: LegState<unknown>): void {
  delete leg.hold
}

/**
 * Take a leg back to step 0 for a rewind of its recording: a new epoch, so that frames from the recording it replaces
 * are dropped (`pushFrames`), and an empty ring with no end, which the leg's first frames under that epoch fill
 * (hidden-recording spec §5.4). The `rewind` request is the caller's, as a reset's request is.
 */
export function rewindLeg(leg: LegState<unknown>): void {
  leg.epoch += 1
  emptyRing(leg)
  leg.done = null
  clearLegHold(leg)
  leg.running = false
}

/**
 * Start `leg`'s run to its end, or to `to`: the ring following, `running` set, the `run` posted, and the heads
 * reported through `report` at once, not at the draw's frame, since the worker paces a run to the head the page last
 * reported (spec §5.1) and a tab in the background, where a link opens, paints no frame. `⏭`'s press, a `⏭` that
 * waited for its view's new run, and a link's position each start one here. Says whether it did. **ONLY WHILE THE WORKER
 * HOLDS THE LEG'S RECORDING**: not while a compile is awaited, nor for frames of a generation the client has moved past,
 * where the worker would drop the `run` and leave the leg `running` with nothing recording it. **AND NEVER ON A HELD
 * CLIF RING**, which is posted no `run` (hidden-recording spec §6, call 21).
 */
export function startRun(
  leg: LegState<unknown>,
  key: LegKey,
  client: SessionClient,
  to: number | null,
  report: () => void,
): boolean {
  if (isLegHeld(leg) || client.awaitingRun || leg.gen !== client.gen) return false
  leg.running = true
  leg.hist.follow(true)
  client.run(key, leg.epoch, to)
  report()
  return true
}

/**
 * Whether `leg`'s ring is one a rewind emptied and its first frames have not come (`ControlState.rewinding`): empty at
 * an epoch above 0, which a compile's reset puts to 0, or while held what its hold says.
 */
function legRewinding(leg: LegState<unknown>): boolean {
  return leg.hold?.rewinding ?? (leg.epoch > 0 && leg.hist.length === 0)
}

/**
 * A leg nothing has recorded yet: a budget of `bytes` and an empty ring of that, no end nor run length, not playing,
 * shown nor running, epoch and generation 0, with `status`. **`_leg` IS READ BY `tsc` ALONE**: it picks `K`, so that
 * the ring holds that leg's own frames (`SessionLegs`' doc). The status is copied, so legs built from one status share
 * no object.
 */
export function freshLeg<K extends Leg>(_leg: K, bytes: number, status: LegAvailability): LegState<LegFrame[K]> {
  return {
    hist: new History<LegFrame[K]>(bytes, lookahead(bytes).high),
    budget: bytes,
    status: { available: status.available, reason: status.reason },
    done: null,
    playing: false,
    shown: false,
    epoch: 0,
    gen: 0,
    running: false,
    pressedAhead: new Map(),
    total: null,
    totalCapped: false,
  }
}

/** Whether a leg is there and, when it is not, why — all of a leg's status that `resetLegs` reads. */
export type LegAvailability = { readonly available: boolean; readonly reason: string }

/**
 * What a `PaneSlot` needs from a pane, and nothing more.
 *
 * A STRUCTURAL TYPE RATHER THAN `LambdaPane | TmPane | RxmPane`, for the reason `ClientPort` exists one
 * module over: everything the slot does is resolve its leg and call a method, and none of it needs
 * a DOM. `tests/node/sessions.test.ts` drives slots with recording fakes, which is where what a slot hands its pane
 * is asserted without a browser.
 *
 * `LambdaPane` SATISFIES `PaneView<LambdaState>`, `TmPane` `PaneView<TmState>` AND `RxmPane`
 * `PaneView<RxmState>`, with no `implements PaneView` clause on any — the parameterisation is what makes
 * handing the wrong pane to a slot a type error rather than a runtime surprise.
 */
export type PaneView<T> = {
  /**
   * `before` is the frame one step before `frame`, `null` where the ring keeps none. **AN END FRAME CAN LACK WHERE THE
   * RUN STOPPED**: the TM's `halt` and overflow guard are each one state that several instructions can enter, and only
   * the step before says which one ran.
   */
  render(frame: T | null, controls: ControlState, before: T | null): void
  /**
   * **`choices` RIDES THE CALL THAT MOUNTS THE CONTROL, WHICH IS WHY IT IS HERE AND NOT ON A SETTER OF
   * ITS OWN.** The split control is the split menu (`view-header.ts`'s `viewMenu`), built on open from a
   * fact only the app can produce — whether the layout tree is currently without a source leaf. Two routes could reach the pane from `draw()`'s per-frame
   * loop: widen this call, or add a sibling setter beside it. This one is the narrower claim: `tiled`
   * is what puts the split items in the menu at all, so a caller that can offer the gesture has, in the
   * same statement, said what the gesture may create. A sibling setter would make that two calls with
   * an ordering between them — a split item mountable while the list behind it was still whatever the
   * previous frame left.
   *
   * THE VALUE IS READ ON OPEN, NOT ON ARRIVAL. The panes store it in a field and hand `viewMenu` a
   * thunk over that field, so this call costs a field write on every recorded frame during playback and
   * the menu that reads it is built at most once per user gesture — `viewMenu`'s own doc has the
   * argument for why the thunk exists rather than a list handed over at construction.
   */
  setLayoutControls(canClose: boolean, tiled: boolean, choices: SplitChoices): void
  /**
   * Whether this view draws its own step controls — `false` while the
   * `steps` switch is `bar` (Plan 7 part 2 spec §8).
   *
   * **REMOVED, NOT HIDDEN** (umbrella §4 rule 4): the bar is the only step control on the page while it is
   * up, so a view's own are a control that cannot apply there.
   *
   * DRIVEN FROM `draw()`'s PER-FRAME PASS: it is a fact about the WORKSPACE rather than about the frame
   * just rendered, so the per-frame pass is the only hook a caller with no render loop of its own has.
   */
  setStepsShown(shown: boolean): void
}

/**
 * One leg's `ControlState` — what a step control of `slot`'s view shows for it.
 *
 * **ONE FUNCTION BECAUSE THERE ARE TWO STEP CONTROLS** (Plan 7 part 2 spec §8): a view's own, and the one
 * bar. The bar drives a leg it reaches through the layout rather than through a slot it owns, so it cannot
 * go through `PaneSlot.render` — and a second copy of this argument list is the two-places-to-be-wrong
 * failure `LegState`'s own doc refuses.
 *
 * **THE `awaitingRun` READ IS THE CLIENT'S AND NOT THE LEG'S** — the generation is the client's, and every leg
 * shares it. That is exactly the subtlety a hand-copied second version would lose, and it is
 * why this is one function rather than two copies.
 */
export function legControlState<K extends Leg>(
  client: SessionClient,
  leg: LegState<LegFrame[K]>,
  slot: PaneSlot<K>,
): ControlState {
  const awaitingRun = client.awaitingRun || (isLegHeld(leg) && leg.gen !== client.gen)
  return controlState({
    available: leg.status.available,
    reason: leg.status.reason,
    head: leg.hist.head,
    length: leg.hist.length,
    hasNext: leg.hist.hasNext(stopsOf(slot)),
    oldestStep: leg.hist.oldestStep,
    currentStep: leg.hist.currentStep,
    newestStep: leg.hist.newestStep,
    evicted: leg.hist.evicted,
    done: leg.done,
    awaitingRun,
    playing: leg.playing,
    pending: awaitingRun ? null : (leg.pending ?? null),
    rewinding: legRewinding(leg),
    stepOwed: leg.hist.stepOwed,
    running: leg.running || toEndAhead(leg, slot),
    total: leg.total,
    totalCapped: leg.totalCapped,
  })
}

/** The stops of `slot`'s view, asked for each frame, so that a setting changed since is the one gone by. */
export function stopsOf<K extends Leg>(slot: PaneSlot<K>): Stops<LegFrame[K]> {
  return (frame) => slot.stopsAt(frame)
}

/**
 * Owe a head that `⏭`'s run left on the newest frame a step to the next stop of `slot`'s view, unless it is on one.
 * **SO THE VIEW DOES NOT REST INSIDE A SETUP IT GOES OVER**, where the ring that followed the recording may have been.
 */
export function onToStop<K extends Leg>(leg: LegState<LegFrame[K]>, slot: PaneSlot<K>): void {
  const { current } = leg.hist
  if (current !== undefined && !slot.stopsAt(current)) leg.hist.awaitStep(stopsOf(slot))
}

/**
 * `onToStop` for a ring no frame is to come to, as a held one is: the head goes back to the last stop of `slot`'s view,
 * rather than on to one that would never come.
 */
function backToStop<K extends Leg>(leg: LegState<LegFrame[K]>, slot: PaneSlot<K>): void {
  const { current } = leg.hist
  if (current !== undefined && !slot.stopsAt(current)) leg.hist.back(stopsOf(slot))
}

/**
 * One pane slot: which leg it shows, and the resolution every render goes through.
 *
 * `K` IS FIXED AT CONSTRUCTION AND `leg` IS `readonly`, so `resolve` returns `LegState<LegFrame[K]>` exactly, and
 * aliasing two legs cannot be written without `as unknown as LegState<TmState>`. The cast a mutation needs is the
 * evidence the types hold.
 *
 * WHAT IS GIVEN UP, SAID PLAINLY RATHER THAN LEFT TO BE NOTICED: a slot cannot be pointed at ANOTHER
 * leg. The λ pane cannot be made to show a TM leg, because a `LambdaPane` renders `LambdaState` and
 * there is no second renderer in the slot to swap to.
 *
 * **A PICK NAMING ANOTHER KIND IS ACTED ON BY REPLACING THE PANE, NOT BY MOVING THIS SLOT.**
 * `pane-host.ts`'s `paneEvents.pick` answers a pick of another kind by changing the LEAF's kind — `setLeafKind`,
 * keeping its place and size — and letting `applyLayout` build a fresh entry: a different `PaneSlot`, on the picked
 * kind's leg, a different pane class and the same host. A kind change is a new slot rather than a mutated one, so `K`
 * never has to change: the pane and the slot are replaced together.
 */
export class PaneSlot<K extends Leg> {
  readonly leg: K
  #key: LegKey
  #rxmKey: LegKey | null
  /** In an object with a method, as `History`'s step owed is, so that a `PaneSlot<K>` is a `PaneSlot<Leg>`. */
  #setting: { stops(frame: LegFrame[K]): boolean } = { stops: everyFrame }

  constructor(leg: K, key: LegKey = defaultLegKey(leg)) {
    if (legOfKey(key) !== leg) throw new Error(`key ${key} does not match leg ${leg}`)
    this.leg = leg
    this.#key = key
    this.#rxmKey = rxmKeyOf(key)
  }

  /** The canonical `LegKey` this slot resolves in `Session`. */
  get key(): LegKey {
    return this.#key
  }

  /** The backing `rxm:<optHex>` key for `rxm`, `clif`, `asm`, or `llvm` slots; `null` for `lambda` and `tm`. */
  get rxmKey(): LegKey | null {
    return this.#rxmKey
  }

  /** Retarget this slot to another canonical key of the same `Leg`. */
  setKey(key: LegKey): void {
    if (legOfKey(key) !== this.leg) throw new Error(`key ${key} does not match leg ${this.leg}`)
    this.#key = key
    this.#rxmKey = rxmKeyOf(key)
  }

  /** Whether this view's step buttons rest on `frame`: on every one until `setStops` says otherwise. */
  stopsAt(frame: LegFrame[K]): boolean {
    return this.#setting.stops(frame)
  }

  /** Have this view's step buttons rest on `stops` alone, a play it started and a step it is owed among them. */
  setStops(stops: Stops<LegFrame[K]>): void {
    this.#setting = { stops }
  }

  /**
   * The leg this slot shows.
   *
   * SEPARATE FROM `render` BECAUSE THE TM SLOT HAS TO LOOK AT ITS FRAME BEFORE IT PAINTS. `draw()`
   * computes the δ-table's running focus from its frame's `source_node` and must hand it over
   * with `TmPane.setFocus` BEFORE `render`, or the render pass builds every row against the previous
   * frame's focus and a second pass immediately rebuilds them (see `draw()`'s own note).
   */
  resolve(session: Session): LegState<LegFrame[K]> {
    return session.leg<K>(this.#key)
  }

  /**
   * Paint the pane from `leg`.
   *
   * `leg` IS A PARAMETER AND IT IS `resolve`'s OWN OUTPUT — see `resolve` for why the two are split. Passing the
   * wrong LEG KIND is a type error, which is `K` doing the only work it can do here.
   */
  render(session: Session, pane: PaneView<LegFrame[K]>, leg: LegState<LegFrame[K]>): void {
    pane.render(leg.hist.current ?? null, legControlState(session.client, leg, this), leg.hist.previous ?? null)
  }
}
