import { lookahead } from './protocol'

/**
 * Which frames the step buttons rest on: a step goes to the next of these, and over the frames between. **THE FRAME A
 * RUN ENDS ON MUST BE ONE**, or a step owed inside what is stepped over would never be paid.
 */
export type Stops<T> = (frame: T) => boolean

/** The stops of a view that steps over nothing. */
export const everyFrame: Stops<unknown> = () => true

/**
 * A byte-budgeted ring of recorded frames, and the play head that walks it.
 *
 * THE BUDGET IS BYTES, NOT FRAMES. A λ frame's size depends on the program (`frame_cost_probe`
 * measures it), so "keep 1,000 frames" would be a memory policy spanning three orders of magnitude
 * depending on what the user typed.
 *
 * GENERIC OVER THE FRAME, AND SIZING IS THE CALLER'S JOB. `lambdaFrameBytes`/`tmFrameBytes` live in
 * `protocol.ts` beside the budgets they are spent against; this class knows only how to add numbers
 * up. That is also what keeps it DOM-free and node-testable.
 *
 * **AN EVICTION MOVES NO FRAME THE RING KEEPS.** The oldest frame is dropped by emptying its place and
 * moving `#start` past it, and the emptied places are cut off in one copy once there are as many of
 * them as frames kept, so an eviction's work does not grow with the frames the ring holds. Not a
 * `shift`: V8 trims a small array in place, but on one as large as a full TM history a `shift` moves
 * every element.
 */
export class History<T> {
  /**
   * The frames, the oldest kept at `#start`. **THE PLACES BEFORE `#start` ARE EVICTED FRAMES'**, each emptied as its
   * frame goes so that nothing here keeps it alive, until `#evict` cuts them off.
   */
  #frames: (T | undefined)[] = []
  /** What each frame in `#frames` cost, at the same index. */
  #sizes: number[] = []
  /** Where the oldest kept frame is in `#frames` and `#sizes`. */
  #start = 0
  #bytes = 0
  #budget: number
  /** The step number of the oldest kept frame. Non-zero exactly when something has been evicted. */
  #firstStep = 0
  /** The play head, counted from the oldest kept frame. */
  #head = 0
  /**
   * Whether `push` carries the head to the newest frame. **ON ONLY WHEN TOLD** (`follow`), so a run opens on step 0,
   * ready to step from its start, and a head stepped or played onto the newest frame is not carried off by the frames
   * that arrive after it.
   */
  #following = false
  /**
   * The stops of the step the head is owed (`awaitStep`), or `null`. **IN AN OBJECT WITH A METHOD**: a field that is a
   * function of `T` would keep a `History<LegFrame[K]>` from being taken as a `History<unknown>`.
   */
  #owed: { stops(frame: T): boolean } | null = null
  /** How far the worker records past a head it was told of before it pauses: its high mark (`#movedOn`). */
  #ahead: number
  /** The largest frame pushed, or put in the newest frame's place, since the ring was last emptied. */
  #largest = 0

  constructor(budgetBytes: number, aheadBytes = 0) {
    this.#budget = budgetBytes
    this.#ahead = aheadBytes
  }

  get length(): number {
    return this.#frames.length - this.#start
  }

  get head(): number {
    return this.#head
  }

  get current(): T | undefined {
    return this.#frames[this.#start + this.#head]
  }

  /**
   * The newest frame kept, wherever the head is, or `undefined` in an empty ring: the frame `replaceNewest` replaces.
   */
  get newest(): T | undefined {
    return this.length > 0 ? this.#frames[this.#frames.length - 1] : undefined
  }

  /**
   * The frame one step before the head, or `undefined` at the oldest frame kept, which an eviction moves past step 0.
   */
  get previous(): T | undefined {
    return this.#head > 0 ? this.#frames[this.#start + this.#head - 1] : undefined
  }

  /**
   * The step number of the oldest RETAINED frame. §6's contract for scrubbing past the eviction
   * point is stated in this number: the UI says where history begins rather than pretending it
   * begins at zero.
   */
  get oldestStep(): number {
    return this.#firstStep
  }

  get newestStep(): number {
    return this.#firstStep + Math.max(0, this.length - 1)
  }

  get currentStep(): number {
    return this.#firstStep + this.#head
  }

  get evicted(): boolean {
    return this.#firstStep > 0
  }

  get stepOwed(): boolean {
    return this.#owed !== null
  }

  /** Whether a frame past the head is one of `stops`: whether `forward` would move it. */
  hasNext(stops: Stops<T> = everyFrame): boolean {
    return this.#next(stops) !== null
  }

  /** Where the first of `stops` past the head is, counted from the oldest kept frame as the head is. */
  #next(stops: Stops<T>): number | null {
    for (let i = this.#head + 1; i < this.length; i += 1) if (stops(this.#at(i))) return i
    return null
  }

  /** The frame `i` past the oldest kept one, `i` being less than `length`. */
  #at(i: number): T {
    return this.#frames[this.#start + i] as T
  }

  /**
   * Append a frame. The head goes to it while following; else it pays a step owed, if it is one of that step's stops.
   * **FOLLOWING WINS OVER A STEP OWED**, and drops it.
   */
  push(frame: T, bytes: number): void {
    this.#frames.push(frame)
    this.#sizes.push(bytes)
    this.#bytes += bytes
    this.#largest = Math.max(this.#largest, bytes)
    if (this.#following) {
      this.#head = this.length - 1
      this.#owed = null
    } else this.#pay(frame)
    this.#evict(0)
  }

  /**
   * Pay a step owed, now that `newest` has come, if that is one of its stops. **THE HEAD GOES TO THE FIRST STOP PAST IT,
   * NOT TO `newest`**: a view's setting can change while the step is owed, and make stops of frames before that one.
   */
  #pay(newest: T): void {
    const owed = this.#owed
    if (owed === null || !owed.stops(newest)) return
    const next = this.#next((frame) => owed.stops(frame))
    if (next === null) return
    this.#head = next
    this.#owed = null
  }

  /**
   * Put `frame`, a `frames` reply's `endFrame` (`FramesReply`) or the frame a full cap's end makes of the newest
   * (`replies.ts`'s `AT_A_FULL_CAP`), in the newest frame's place: **NO STEP, SO THE HEAD AND THE STEPS ARE AS THEY
   * WERE**, and a head on the newest frame now stands on `frame`. A step owed to a head behind it is paid if `frame` is
   * a stop where the one it replaces was none, as a run's end inside a setup is. An empty ring takes none. **IT EVICTS
   * NOTHING**: a push evicts to the bytes before the newest frame, which this keeps, and the ring's bytes count
   * `frame`'s, so the next push evicts against what the ring holds.
   */
  replaceNewest(frame: T, bytes: number): void {
    if (this.length === 0) return
    const last = this.#frames.length - 1
    this.#frames[last] = frame
    this.#bytes += bytes - (this.#sizes[last] ?? 0)
    this.#sizes[last] = bytes
    this.#largest = Math.max(this.#largest, bytes)
    this.#pay(frame)
  }

  /**
   * Drop oldest-first, never the head's frame, until the frames BEFORE THE NEWEST fit the budget and `slack` more, so
   * the newest is never dropped: one frame larger than the whole budget is still the frame the user is looking at, and
   * an empty pane is a worse answer than an over-budget one.
   *
   * **THE NEWEST FRAME MAY PASS THE BUDGET BECAUSE THE WORKER'S FIRST FILL DOES.** `streams.ts` checks a fill's charge
   * before each step, so a fill posts up to one frame past its window, and the window is this budget
   * (`LegState.budget`). A ring that held only the budget would drop step 0 of the very recording that filled it,
   * where the head had left that step or the ring followed.
   *
   * **THE EMPTIED PLACES ARE CUT OFF ONCE THEY ARE AS MANY AS THE FRAMES KEPT**, by one copy of the frames kept and
   * their sizes. A cut follows at least as many evictions as the frames it copies, so the copying averages at most one
   * frame and one size per eviction, and between calls each array holds fewer than twice as many places as frames kept.
   */
  #evict(slack: number): void {
    const newest = this.#sizes[this.#sizes.length - 1] ?? 0
    // NOR THE FRAME UNDER THE HEAD (hidden-recording spec §6): frames the worker recorded before it learned of a head
    // moved back would drop it and carry the head on by themselves. A push evicts to the budget, a forward move of the
    // head only past `slack` more (`#movedOn`).
    while (this.#head > 0 && this.#bytes - newest > this.#budget + slack) {
      this.#bytes -= this.#sizes[this.#start] ?? 0
      this.#frames[this.#start] = undefined
      this.#start += 1
      this.#firstStep += 1
      this.#head -= 1
    }
    if (this.#start > 0 && this.#start >= this.length) {
      this.#frames = this.#frames.slice(this.#start)
      this.#sizes = this.#sizes.slice(this.#start)
      this.#start = 0
    }
  }

  /** The head onto frame `i`, clamped, **NOT FOLLOWING** and owing no step: a head put somewhere stays there. */
  seek(i: number): void {
    this.#let()
    if (this.length === 0) return
    this.#head = Math.min(Math.max(i, 0), this.length - 1)
    this.#movedOn()
  }

  /** The head onto the oldest kept frame, not following and owing no step: `↺`'s seek. */
  toStart(): void {
    this.#let()
    this.#head = 0
  }

  /** The head onto the newest of `stops`, not following and owing no step, or left where it is if that is not ahead. */
  toNewest(stops: Stops<T> = everyFrame): void {
    this.#let()
    let i = this.length - 1
    while (i > this.#head && !stops(this.#at(i))) i -= 1
    this.#head = Math.max(i, this.#head)
    this.#movedOn()
  }

  /**
   * `◀`, to the last of `stops` before the head, or to the oldest frame kept, stop or not, where there is none: the
   * frames before that one are gone. **IT LETS GO EVEN WHERE IT CANNOT MOVE**, at the oldest frame: a press of `◀` is
   * the user taking the head.
   */
  back(stops: Stops<T> = everyFrame): boolean {
    this.#let()
    if (this.#head <= 0) return false
    this.#head -= 1
    while (this.#head > 0 && !stops(this.#at(this.#head))) this.#head -= 1
    return true
  }

  /**
   * `▶` and the player's step, to the first of `stops` past the head, which pays a step owed. **WITH NONE RECORDED IT
   * MOVES NOTHING**, not even onto the frames before one, and sets nothing: the caller decides what is owed.
   */
  forward(stops: Stops<T> = everyFrame): boolean {
    const next = this.#next(stops)
    if (next === null) return false
    this.#head = next
    this.#owed = null
    this.#movedOn()
    return true
  }

  /** Follow the newest frame, the head going there now, or stop following, the head staying; both drop a step owed. */
  follow(on: boolean): void {
    this.#owed = null
    this.#following = on
    if (on && this.length > 0) this.#head = this.length - 1
    this.#movedOn()
  }

  /**
   * After a forward move of the head, evict past the budget and ONE RACE'S SLACK: the worker's high mark and
   * `#largest`, which may be larger than any frame still kept. Until it hears of a head moved back, the worker records
   * to its high mark past the reply of the head it last heard of, which the ring holds whole, and checks before each
   * step, so one race lands less than that past the newest frame the ring held, and a forward move after it drops
   * nothing, unless the worker recorded on to the end of a setup (`streams.ts`'s `RecordLeg.inside`). A second race in
   * a row is walked back to here, so the frames before the newest stay within two slacks past the budget (spec §5.3).
   */
  #movedOn(): void {
    this.#evict(this.#ahead + this.#largest)
  }

  /**
   * Owe the head a step to the next of `stops`, which the frame that is one pays (`push`, `replaceNewest`): `▶` at the
   * frontier of a recording still going. It takes the place of a step owed before. **NONE IS OWED WITH A STOP RECORDED
   * PAST THE HEAD ALREADY, NOR ON AN EMPTY RING**, whose first frame is the one the head opens on. `stops` is asked as
   * each frame comes, so it may answer by a setting as that then is.
   */
  awaitStep(stops: Stops<T> = everyFrame): void {
    this.#owed = this.length === 0 || this.hasNext(stops) ? null : { stops }
  }

  /**
   * Empty the ring, whose next frame is step 0. With `budgetBytes`, that is its budget from now on, and its high mark
   * the one of a leg recorded to that budget: **THE ONE PLACE A BUDGET CHANGES**, since the frames a ring holds are of
   * a recording made to the budget it has.
   */
  clear(budgetBytes?: number): void {
    if (budgetBytes !== undefined) {
      this.#budget = budgetBytes
      this.#ahead = lookahead(budgetBytes).high
    }
    this.#frames = []
    this.#sizes = []
    this.#start = 0
    this.#bytes = 0
    this.#largest = 0
    this.#firstStep = 0
    this.#head = 0
    this.#let()
  }

  /** Stop following and drop a step owed: the head is where the caller put it. */
  #let(): void {
    this.#following = false
    this.#owed = null
  }
}
