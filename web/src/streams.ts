/**
 * The session worker's stream engine: each leg of the live session records ahead of its play head between two marks,
 * runs to an end on request, and plays past its cap while a view shows it (hidden-recording spec §5.1-§5.5).
 *
 * **ONE PUMP SERVES EVERY LEG, A CHUNK A TURN**, so that one rule picks the leg that records next (`#pick`): a λ chunk
 * of a long run takes far longer than a TM chunk, and a plain round-robin over every leg would hold a TM that ⏵ plays
 * to the λ leg's pace. **A MODULE OF ITS OWN, NOT `session-worker.ts`**: v8 coverage does not attach to a dedicated
 * worker's context, so the coverage gate cannot see the worker, and a branch written there moves none of its numbers.
 */
import type { LegKey } from './flag-keys'
import { LEGS, perLeg } from './legs'
import type { FramesReply, Leg, LegFrame, RecordEnd } from './protocol'
import { LAMBDA_MEMORY_LIMIT, lookahead, RECORD_CHUNK } from './protocol'

/**
 * One stream's pieces. `K` is the leg kind, `H` the wasm handle that carries it, and `LegFrame[K]` its frame. **A LEG
 * AND ITS HANDLE ARE TYPE PARAMETERS**, so each leg's pieces are checked against its own wasm type and its own
 * `LegFrame`, and nothing is cast back out of a union of frames. The legs are built in the worker, beside the wasm
 * types they call.
 *
 * **EACH LEG'S OWN END IS ITS OWN.** A λ or TM cursor's `RunStatus` is read by `protocol.ts`'s `endOf`; an rxm
 * cursor's status by `protocol.ts`'s `rxmRecordEnd`, which names a full cap where the other two have none to name.
 */
export type RecordLeg<K extends Leg = Leg, H = unknown> = {
  /** The canonical key whose books a stream keeps, and which its `frames` replies carry. */
  readonly key: LegKey
  /** The leg kind whose frame shape, sizer, and priority group this stream uses. */
  readonly leg: K
  /**
   * The leg's window: the charge its first fill stops at, and what its marks are fractions of (`lookahead`). **THE
   * BUDGET OF THE PAGE'S RING FOR IT** (`LegState.budget`): a smaller one would let step 0 go once the head left it.
   */
  readonly budget: number
  /**
   * The live handle, when generation `gen` still owns it and its kind has this leg; otherwise `null`.
   *
   * **ASKED BEFORE EVERY CHUNK, NEVER CAPTURED.** A chunk can come after what its leg was stepping was freed, and asking
   * again is how it sees that and returns rather than calling into a freed handle.
   */
  handle(gen: number): H | null
  /** Whether the leg compiled: a leg that did not has no cursor to step. */
  available(handle: H): boolean
  /** The frame the cursor stands on now. */
  frame(handle: H): LegFrame[K]
  /** What a frame costs against the leg's window and marks. */
  bytes(frame: LegFrame[K]): number
  /**
   * Whether `frame` is one that a view may step over (`PaneSlot.stopsAt`), inside a function's setup. **THE LEG PAUSES ON
   * NONE**: a head at the setup's start waits for its end, and only a head that moves lets a paused leg go on, so one
   * paused short of that end would hold `▶` for ever. Whichever views show the leg, since the worker is not told of
   * their settings. A leg of a kind with no setups leaves it out.
   */
  inside?(frame: LegFrame[K]): boolean
  /** Advance the cursor one step; `false` once it is finished and did not move. */
  step(handle: H): boolean
  /** How the cursor's run ended, read from the leg's status once a step did not move it. */
  end(handle: H): RecordEnd
  /** Raise the cursor's cap by what one `continue` grants (`EXTEND_STEPS`, and `EXTEND_CELLS` on the TM leg). */
  raise(handle: H): void
  /** Take the cursor back to step 0. */
  rewind(handle: H): void
  /**
   * The frame the cursor stands on once its run has `ended`, which replaces the leg's newest frame (`FramesReply`'s
   * `endFrame`). **A LEG WHOSE CURSOR CAN END WITHOUT A STEP SAYS SO HERE**: a clif or llvm trap or broken run counts no
   * step, so the last step's frame still names the instruction that failed as next, which this frame corrects. The λ
   * and TM legs, and the rxm and asm legs, which count a fault as a step of its own (`session.rs`'s `RxmLeg::step`,
   * `AsmSession.step`), leave it out. **NOT READ AT A FULL STACK, HEAP OR FRAMES CAP**, which ends a leg without a
   * step too: the cursor's state names the instruction the cap refused as next on purpose (`RxmState::next`), so the
   * page makes that end's frame from the newest itself (`replies.ts`'s `AT_A_FULL_CAP`).
   */
  endFrame?(handle: H): LegFrame[K]
  /**
   * Drop what no step from `step` on needs, `step` being the oldest the page's ring keeps (spec §5.5, call 26). The λ
   * leg's alone: its checkpoints are what grows with its run.
   */
  forget?(handle: H, step: number): void
}

/** A leg's mode (spec §5.1). A first fill is not one: `Streams.filling` says it, beside the leg's mode. */
export type Mode = 'follow' | 'play-past-cap' | 'run' | 'ended'

/** Where a leg's play head is and the oldest step its ring keeps, as the page's latest `head` for the leg's epoch says. */
export type HeadAt = {
  readonly step: number
  readonly playing: boolean
  readonly shown: boolean
  readonly oldest: number
}

/** What the engine needs of the worker. */
export type StreamHost = {
  /**
   * Each key's epoch, read from the host's record: an `ensure-leg` request raises its key's there before it calls
   * `fresh`, which must see it. The host must zero epochs on reset and must set `key`'s epoch to the rewind's `epoch`
   * in `rewind`'s `hold` callback so later requests that raise `key`'s epoch supersede the rewound stream.
   */
  epoch(key: LegKey): number
  /** Whether generation `gen` still owns what is live. */
  owns(gen: number): boolean
  post(reply: FramesReply): void
  /** One macrotask, so that a request is taken between chunks. */
  yieldToEventLoop(): Promise<void>
  /** The wasm memory the λ leg's session lives in, in bytes. */
  memory(): number
  /** A `result` is due for `gen`. */
  result(gen: number): void
  /**
   * A chunk of `key` threw `thrown`: that key has stopped, and the host says so. **FOR A KEY OF `build`'S THE HOST MUST
   * END THE GENERATION**: a fill with a throw in it owes no `result`, and one that `fresh` left to it would never come.
   */
  failed(key: LegKey, gen: number, thrown: unknown): void
}

/** A posted reply's last step, the stream's charge at its end, and the reply's own charge. */
type Reply = { readonly step: number; readonly end: number; readonly size: number }

/** One key's books, replaced whole when the key starts from step 0. */
type Books = {
  readonly key: LegKey
  readonly leg: Leg
  /** `null` for a key with nothing to step: not compiled, or its stream dropped. */
  readonly piece: RecordLeg<Leg, unknown> | null
  /** The leg's window and marks, its piece's `budget` and that one's `lookahead`. */
  readonly budget: number
  readonly marks: ReturnType<typeof lookahead>
  readonly gen: number
  /** The epoch the stream started under; a chunk finding the host's moved past it returns without a post. */
  readonly epoch: number
  mode: Mode
  filling: boolean
  /** The cursor's own frame goes out first, in the next chunk: a stream from step 0 that announced none. */
  initial: boolean
  /** The charge since step 0, step 0 included. */
  charge: number
  /**
   * The replies a head can stand in, oldest first. A reply that ends a whole window behind the newest step is dropped:
   * as a rule the page's ring has let its frames go by then. A head left on step 0 keeps its frame, though, and then
   * counts as in the oldest reply kept (`#ahead`). **SO A LEG WHOSE WINDOW IS ABOUT ONE CHUNK RECORDS PAST ITS FIRST
   * FILL**, up to its high mark: that reply is the newest too, and nothing is ahead of a head in the newest one.
   */
  readonly replies: Reply[]
  newest: number
  /** Whether the newest frame is inside a setup (`RecordLeg.inside`). */
  inside: boolean
  head: HeadAt | null
  paused: boolean
  to: number | null
  done: RecordEnd | null
  /** The memory when the λ leg last started from step 0 (spec §5.5). */
  readonly mark: number
  /** When the key last had a turn, so that turns go round a group. */
  served: number
  /** When its run was asked for, by the count of `served`: 0 if a compile asked for it, until a rewind (`sooner`). */
  readonly asked: number
}

/** Fills awaited together; `owes` answers at their end whether a `result` is due, and is `null` for a rewind's. */
type Fill = {
  readonly gen: number
  /** Whether it is `build`'s, whose `result` names every run held by then. */
  readonly builds: boolean
  readonly legs: Set<LegKey>
  readonly owes: (() => boolean) | null
  readonly resolve: () => void
  /** A key threw in the fill, which then owes no `result`: one would promise that key's part, and it has none. */
  failed: boolean
}

const idle = (key: LegKey, leg: Leg, gen: number, served: number, budget: number): Books => ({
  key,
  leg,
  piece: null,
  budget,
  marks: lookahead(budget),
  gen,
  epoch: 0,
  mode: 'ended',
  filling: false,
  initial: false,
  charge: 0,
  replies: [],
  newest: -1,
  inside: false,
  head: null,
  paused: false,
  to: null,
  done: null,
  mark: 0,
  served,
  asked: 0,
})

/** Whether `⏵` plays `b`'s run in a view on the page. */
const plays = (b: Books): boolean => b.head?.playing === true && b.head.shown

/**
 * Whether `b`'s run is owed a first chunk, as one with no turn since it was asked for is: a view may have nothing of it
 * to show yet. **A COMPILE'S RUN, WHOSE `asked` IS 0, IS OWED ONE ONLY WHILE ONE ASKED FOR `since` FILLS**: it would
 * else wait for all of that fill, its view on the program before. A run whose step 0 was announced has that to show.
 */
const unserved = (b: Books, since: boolean): boolean => b.served < b.asked || (since && b.initial)

/**
 * Which of two first fills of one kind records next: one owed a first chunk (`unserved`), then one that plays, then the
 * one asked for last. **A VIEW STAYS ON ITS OLD RUN UNTIL THE NEW ONE HAS FRAMES** (`view-legs.ts`), and in the order
 * they were asked for those would come after all of the old one's fill. **A RUN THAT PLAYS DOES NOT WAIT FOR THE REST
 * OF THE FILL OF ONE THAT DOES NOT**: its play would stop at the newest step it has. A compile asks for its runs
 * together, so with none asked for `since` each is recorded whole, in its order, and one that plays before its first
 * turn waits.
 */
const sooner = (a: Books | null, b: Books, since: boolean): Books => {
  if (a === null) return b
  const owed = unserved(a, since)
  if (owed !== unserved(b, since)) return owed ? a : b
  const goesOn = (x: Books): boolean => plays(x) && (since || x.served > x.asked)
  if (!owed && goesOn(a) !== goesOn(b)) return goesOn(a) ? a : b
  return b.asked > a.asked ? b : a
}

export class Streams {
  readonly #host: StreamHost
  readonly #books = new Map<LegKey, Books>()
  /**
   * A table by leg, so that `tsc` checks a chunk's leg and frames together: it refuses a reply generic in its leg
   * posted straight to `post`, which takes the union of replies.
   */
  readonly #post: { readonly [L in Leg]: (reply: FramesReply<L>) => void }
  #fills: Fill[] = []
  #pumping = false
  #turns = 0

  constructor(host: StreamHost) {
    this.#host = host
    this.#post = perLeg(() => (reply: FramesReply) => host.post(reply))
  }

  /** Every key's books handed back: no streams, and every fill awaited let go with no `result`. */
  reset(): void {
    for (const fill of this.#fills) fill.resolve()
    this.#fills = []
    this.#books.clear()
  }

  /**
   * A new generation's streams: the books reset, every leg's step-0 frame to `announce`, charged, then each leg's first
   * fill, and one `result` once every leg built has filled or ended. **THE λ LEG'S MARK IS READ BEFORE ITS STEP-0
   * FRAME** is built.
   */
  async build(
    gen: number,
    legs: readonly RecordLeg[],
    announce: (first: Record<LegKey, LegFrame[Leg] | null>) => void,
  ): Promise<void> {
    this.reset()
    const first: Record<LegKey, LegFrame[Leg] | null> = {}
    for (const leg of legs) first[leg.key] = this.#begin(gen, leg)
    announce(first)
    const built = legs.map((leg) => leg.key).filter((key) => this.#books.get(key)?.filling === true)
    await this.#fill(gen, built, () => this.#host.owns(gen), true)
  }

  /**
   * A key whose handle was just built, recorded from step 0 under `epoch` when that is the key's, then a `result`.
   * **NONE WHILE `build`'S FILL IS OPEN**: it would give the compile's runs that still fill as unfinished, and the
   * `result` that `build` owes names this run too. A run that ends outside its first fill, in a refill or after a
   * rewind, still brings one then, which `build`'s puts right.
   *
   * Pass `{ compiled: true }` for a run that `gen`'s compile asked for, whose handle was not ready for `build`: it then
   * has its place among that compile's runs (`sooner`).
   */
  async fresh<K extends Leg, H>(
    gen: number,
    leg: RecordLeg<K, H>,
    epoch: number,
    announce?: (first: LegFrame[K] | null) => void,
    options?: { readonly compiled?: boolean },
  ): Promise<void> {
    const held = leg.handle(gen)
    if (epoch !== this.#host.epoch(leg.key) || held === null || !leg.available(held)) return
    const asked = options?.compiled === true ? 0 : this.#count()
    let b: Books
    if (announce !== undefined) {
      const opened = this.#beginAt(gen, leg, epoch, asked)
      b = opened.books
      announce(opened.first)
    } else {
      b = this.#open(leg, gen, epoch, true, asked)
    }
    this.#settle(leg.key)
    await this.#fill(
      gen,
      [leg.key],
      () =>
        !this.#fills.some((f) => f.builds) &&
        this.#host.owns(gen) &&
        this.#host.epoch(leg.key) === epoch &&
        this.#books.get(leg.key) === b,
    )
  }

  /**
   * Remove `key`'s books, handle, and any active fill membership. Pass `{ failed: true }` on throw paths so dropping a
   * failing stream cannot close an active fill with a `result`.
   */
  drop(key: LegKey, options?: { readonly failed?: boolean }): void {
    this.#books.delete(key)
    this.#settle(key, undefined, options?.failed === true)
  }

  /**
   * One key back to step 0 under `epoch`, newer than the key's, and its first fill again, with no `result` of its
   * own. **`hold` RUNS BEFORE THE CURSOR GOES BACK AND BEFORE PRIOR FILLS SETTLE**, so it records where the key stood
   * and mirrors `epoch` into the host before a superseded `fresh` fill checks `owes`.
   */
  async rewind(gen: number, key: LegKey, epoch: number, hold: () => void): Promise<void> {
    const b = this.#books.get(key)
    const piece = b?.piece ?? null
    if (b === undefined || piece === null || epoch <= this.#host.epoch(key)) return
    const held = piece.handle(gen)
    if (held === null || !piece.available(held)) return
    hold()
    piece.rewind(held)
    this.#open(piece, gen, epoch, true, this.#count())
    this.#settle(key)
    await this.#fill(gen, [key], null)
  }

  /** The page's play head for `key`: what pauses and resumes `follow`, and what lets a key play past its cap. */
  head(gen: number, key: LegKey, epoch: number, at: HeadAt): void {
    const b = this.#books.get(key)
    if (b === undefined || !this.#holds(b, gen, epoch)) return
    b.head = at
    if (b.mode === 'follow' || b.mode === 'play-past-cap') b.mode = plays(b) ? 'play-past-cap' : 'follow'
    if (b.done === 'capped' && plays(b)) this.#raise(b)
    if (b.paused && this.#ahead(b) < b.marks.low) b.paused = false
    this.#wake()
  }

  /**
   * ⏭, or a link's position at `to`: record to the end, the cap, `to` or a `stop`, pausing between the marks as
   * `follow` does. **A RUN IS PACED TO THE PAGE'S HEAD**, which follows the run and is reported after each of its
   * replies (spec §5.7), so what the page has not yet handled stays within the high mark.
   */
  run(gen: number, key: LegKey, epoch: number, to: number | null): void {
    const b = this.#books.get(key)
    if (b === undefined || !this.#holds(b, gen, epoch) || b.mode === 'ended' || b.done === 'capped') return
    if (to !== null && b.newest >= to) return
    b.mode = 'run'
    b.to = to
    this.#wake()
  }

  /** End a run where it got to: the key follows its head again, and records on to its high mark. */
  stop(gen: number, key: LegKey, epoch: number): void {
    const b = this.#books.get(key)
    if (b !== undefined && this.#holds(b, gen, epoch) && b.mode === 'run') this.#leaveRun(b)
  }

  /** `continue`: a capped key's cap raised once, and the key back to `follow`. */
  continue(gen: number, key: LegKey, epoch: number): void {
    const b = this.#books.get(key)
    if (b === undefined || !this.#holds(b, gen, epoch) || b.done !== 'capped' || !this.#raise(b)) return
    b.mode = 'follow'
    this.#wake()
  }

  filling(): Readonly<Record<LegKey, boolean>> {
    const out: Record<LegKey, boolean> = {}
    for (const [key, b] of this.#books) out[key] = b.filling
    return out
  }

  mode(key: LegKey): Mode {
    return this.#books.get(key)?.mode ?? 'ended'
  }

  /** Opens `leg` in its first fill and reads its step-0 frame, charged; `null` for a leg with nothing to step. */
  #begin<K extends Leg>(gen: number, leg: RecordLeg<K, unknown>): LegFrame[K] | null {
    const held = leg.handle(gen)
    if (held === null || !leg.available(held)) return null
    return this.#beginAt(gen, leg, 0, 0).first
  }

  /** Opens `leg` at `epoch` with its step-0 frame already read and charged so subsequent chunks start at step 1. */
  #beginAt<K extends Leg>(
    gen: number,
    leg: RecordLeg<K, unknown>,
    epoch: number,
    asked: number,
  ): { books: Books; first: LegFrame[K] } {
    const held = leg.handle(gen) as unknown
    const books = this.#open(leg, gen, epoch, false, asked)
    const first = leg.frame(held)
    books.charge = leg.bytes(first)
    books.newest = first.step
    books.inside = leg.inside?.(first) ?? false
    books.replies.push({ step: first.step, end: books.charge, size: books.charge })
    return { books, first }
  }

  /** `leg`'s books handed to a stream from step 0 under `epoch`, in its first fill; the λ leg's mark read now. */
  #open<K extends Leg>(leg: RecordLeg<K, unknown>, gen: number, epoch: number, initial: boolean, asked: number): Books {
    const b: Books = {
      ...idle(leg.key, leg.leg, gen, this.#books.get(leg.key)?.served ?? 0, leg.budget),
      piece: leg,
      epoch,
      mode: 'follow',
      filling: true,
      initial,
      mark: leg.leg === 'lambda' ? this.#host.memory() : 0,
      asked,
    }
    this.#books.set(leg.key, b)
    return b
  }

  #holds(b: Books, gen: number, epoch: number): boolean {
    return (
      b.piece !== null &&
      b.gen === gen &&
      this.#host.owns(gen) &&
      b.epoch === epoch &&
      this.#host.epoch(b.key) === b.epoch
    )
  }

  /** Raise a capped leg's cap; `false` when its generation holds no cursor for it. */
  #raise(b: Books): boolean {
    const held = b.piece?.handle(b.gen) ?? null
    if (b.piece === null || held === null) return false
    b.piece.raise(held)
    b.done = null
    return true
  }

  #leaveRun(b: Books): void {
    b.mode = plays(b) ? 'play-past-cap' : 'follow'
    b.to = null
  }

  /** The charge recorded past the reply the head stands in: the head's step, to within one reply (§5.3). */
  #ahead(b: Books): number {
    const at = b.head?.step ?? 0
    const reply = b.replies.find((r) => r.step >= at)
    return reply === undefined ? 0 : b.charge - reply.end
  }

  /**
   * Whether `b` records when its turn comes. **A LEG'S PAUSE IS SET HERE**, where every way into `follow` and `run`
   * passes (a fill's end, a run's start and end, a `continue`), so none posts an empty chunk to find it out.
   */
  #eligible(b: Books): boolean {
    if (b.piece === null || b.mode === 'ended') return false
    if (b.filling) return true
    if (b.done === 'capped') return false
    if (!b.paused && !b.inside && this.#ahead(b) >= b.marks.high) b.paused = true
    return !b.paused
  }

  /**
   * The key whose turn it is. **FIRST ITS KIND** (spec §5.3, with plan call P2's groups): that of a key refilling
   * behind its frontier, then that of a first fill, in `LEGS`' order, then that of a run or a key whose head waits at
   * its frontier, its lookahead at most its newest reply's charge. Turns go round within a group by chunk. **A FIRST
   * FILL WAITS BEHIND A REFILL**, so a clif request or a rewind does not hold a TM that ⏵ plays; during a build, only a
   * key whose own fill has ended can refill. **THEN THE RUN OF THAT KIND**: one owed a first chunk (`unserved`),
   * then a refill, then the other first fills (`sooner`), then the rest.
   */
  #pick(): Books | null {
    let refill: Books | null = null
    let fill: Books | null = null
    let share: Books | null = null
    /** Each kind's own next first fill. */
    const fills = perLeg<Books | null>(() => null)
    /** Whether a run of the kind that was asked for by itself is in its first fill. */
    const since = perLeg(() => false)
    for (const b of this.#books.values()) if (b.filling && b.asked > 0) since[b.leg] = true
    const older = (a: Books | null, b: Books) => (a === null || b.served < a.served ? b : a)
    for (const leg of LEGS) {
      for (const b of this.#books.values()) {
        if (b.leg !== leg || !this.#eligible(b)) continue
        if (b.filling) fills[leg] = sooner(fills[leg], b, since[leg])
        else if (b.mode !== 'run' && this.#ahead(b) > (b.replies.at(-1)?.size ?? 0)) refill = older(refill, b)
        else share = older(share, b)
      }
      fill ??= fills[leg]
    }
    if (refill === null) return fill ?? share
    // A chunk is what the view of a new run waits for. The rest of the fill would hold up a run of the kind that plays.
    const own = fills[refill.leg]
    return own !== null && unserved(own, since[refill.leg]) ? own : refill
  }

  /** The next number of the count that `served` and `asked` are read off. */
  #count(): number {
    this.#turns += 1
    return this.#turns
  }

  #wake(): void {
    if (this.#pumping) return
    this.#pumping = true
    void this.#pump()
  }

  async #pump(): Promise<void> {
    try {
      for (let b = this.#pick(); b !== null; b = this.#pick()) {
        this.#turn(b)
        await this.#host.yieldToEventLoop()
      }
    } finally {
      this.#pumping = false
    }
  }

  /** One chunk of `b`. **A THROW STOPS THE KEY ALONE**: the pump goes on with the others, and the host is told. */
  #turn(b: Books): void {
    b.served = this.#count()
    if (b.piece === null) return
    try {
      this.#chunk(b.piece, b)
    } catch (thrown) {
      b.mode = 'ended'
      b.to = null
      // Settle as failed before notifying the host so a `drop(b.key)` inside `failed` cannot close the fill as clean.
      if (b.filling) this.#settle(b.key, b, true)
      this.#host.failed(b.key, b.gen, thrown)
    }
  }

  #chunk<K extends Leg>(leg: RecordLeg<K, unknown>, b: Books): void {
    const held = leg.handle(b.gen)
    // Deliberate silence: a newer build or request took the stream, and answers for it.
    if (held === null || this.#host.epoch(b.key) !== b.epoch) {
      this.#books.delete(b.key)
      if (b.filling) this.#settle(b.key, b)
      return
    }
    const frames: LegFrame[K][] = []
    const start = b.charge
    const take = (frame: LegFrame[K]) => {
      frames.push(frame)
      b.charge += leg.bytes(frame)
      b.newest = frame.step
      b.inside = leg.inside?.(frame) ?? false
    }
    if (b.initial) {
      b.initial = false
      take(leg.frame(held))
    }
    const base = b.charge - this.#ahead(b)
    let done: RecordEnd | null = null
    // A raise takes a turn of the loop, so that a cap no raise lifts cannot hold the worker.
    for (let n = 0; n < RECORD_CHUNK; n += 1) {
      if (b.filling ? b.charge >= b.budget : !b.inside && b.charge - base >= b.marks.high) break
      if (b.to !== null && b.newest >= b.to) break
      if (leg.step(held)) {
        take(leg.frame(held))
        continue
      }
      const end = leg.end(held)
      if (end === 'capped' && b.mode !== 'run' && plays(b)) leg.raise(held)
      else {
        done = end
        break
      }
    }
    // Against the mark too: wasm memory never shrinks, so the limit alone would stop a rewound leg at its first chunk.
    const memory = leg.leg === 'lambda' && done === null ? this.#host.memory() : 0
    if (memory > LAMBDA_MEMORY_LIMIT && memory > b.mark) done = 'memory-limit'
    // Uncharged: an `ended` leg records nothing more, and a rewind opens new books, so no charge is read after this.
    const endFrame = done === 'ended' ? leg.endFrame?.(held) : undefined
    const reply = { kind: 'frames', key: leg.key, leg: leg.leg, gen: b.gen, epoch: b.epoch, frames, done } as const
    this.#post[leg.leg](endFrame === undefined ? reply : { ...reply, endFrame })
    // `#open` clears the head, so an older epoch's `oldest` is never read; before this epoch's first, 0 drops nothing.
    leg.forget?.(held, b.head?.oldest ?? 0)
    if (frames.length > 0) b.replies.push({ step: b.newest, end: b.charge, size: b.charge - start })
    while (b.charge - (b.replies[0]?.end ?? b.charge) >= b.budget) b.replies.shift()
    // A `done` ending a build's or a `fresh`'s fill is in that fill's `result`, or in the build's while that is open.
    const covered = b.filling && this.#fills.some((f) => f.owes !== null && f.legs.has(b.key))
    if (done !== null) {
      b.done = done
      b.mode = done === 'capped' ? 'follow' : 'ended'
      b.to = null
    } else if (b.to !== null && b.newest >= b.to) this.#leaveRun(b)
    if (b.filling && (done !== null || b.charge >= b.budget)) this.#settle(b.key, b)
    if (done !== null && !covered) this.#host.result(b.gen)
  }

  /** Waits for `keys`' first fills; a fill with nothing to record ends at once. */
  #fill(gen: number, keys: readonly LegKey[], owes: (() => boolean) | null, builds = false): Promise<void> {
    return new Promise<void>((resolve) => {
      const fill: Fill = { gen, builds, legs: new Set(keys), owes, resolve, failed: false }
      this.#fills.push(fill)
      if (keys.length === 0) this.#close(fill)
      else this.#wake()
    })
  }

  /**
   * `key`'s first fill is over, by its end, by what replaced or dropped it, or by a throw (`failed`); `b`, when given,
   * is no longer filling.
   */
  #settle(key: LegKey, b?: Books, failed = false): void {
    if (b !== undefined) b.filling = false
    for (const fill of [...this.#fills]) {
      if (!fill.legs.delete(key)) continue
      if (failed) fill.failed = true
      if (fill.legs.size === 0) this.#close(fill)
    }
  }

  #close(fill: Fill): void {
    this.#fills.splice(this.#fills.indexOf(fill), 1)
    fill.resolve()
    if (!fill.failed && fill.owes?.()) this.#host.result(fill.gen)
  }
}
