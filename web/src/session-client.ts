import type { AsmConfig } from './asm-view'
import type { HeadOf } from './head-report'
import type { Currying, LanguageId } from './lsp-protocol'
import type { Leg, Listing, McTarget, RunReply, RunRequest } from './protocol'

/**
 * What the client needs from a `Worker`, and nothing more.
 *
 * AN INTERFACE RATHER THAN `Worker` SO THE RULE BELOW IS TESTABLE. The staleness check does not need
 * a thread to exercise — it needs an object with two methods.
 */
export type ClientPort = {
  postMessage(m: RunRequest): void
  addEventListener(type: 'message', handler: (e: { data: RunReply }) => void): void
}

export class SessionClient {
  #gen = 0
  #awaitingRun = false
  /** The encoding each generation's run was posted under: `encodingOf`. */
  #encodings = new Map<number, string>()
  #port: ClientPort
  #onSupersede: () => void

  /**
   * @param onSupersede What `supersede` calls once it has claimed a generation: `main.ts` repaints there.
   *
   * REQUIRED, NOT DEFAULTED, so that no site can build a client whose runs start without the panes learning.
   */
  constructor(port: ClientPort, onReply: (r: RunReply) => void, onSupersede: () => void) {
    this.#port = port
    this.#onSupersede = onSupersede
    port.addEventListener('message', (e) => {
      // A `clif-load` HAS NO GENERATION TO MATCH: it says whether the worker holds `pkg-clif`, which outlives every
      // run. NOR IS IT A RUN'S ANSWER, so it ends no wait for one. An `asm-load` says the same of an asm target's
      // packages, and an `llvm-load` of `pkg-llvm`.
      if (e.data.kind === 'clif-load' || e.data.kind === 'asm-load' || e.data.kind === 'llvm-load') {
        onReply(e.data)
        return
      }
      // THE SECOND OF TWO GUARDS AGAINST THE SAME HAZARD, and both are needed. The worker abandons
      // superseded work at a chunk boundary so it does not compute results nobody wants; this drops
      // a reply that was already in flight when the next request was posted, which the worker's own
      // check cannot see. Generation 0 is "no request yet" and matches nothing.
      //
      // A GENERATION PRODUCES MANY REPLIES — `compiled`, then frame batches, then `result` — so
      // this fires repeatedly and nothing here may treat any one of them as terminal.
      if (this.#gen !== 0 && e.data.gen === this.#gen) {
        // CLEARED BEFORE `onReply`, NOT AFTER. `replies.ts` drives the repaint off that call, and a
        // repaint reading the flag while it was still set would paint the withdrawal one frame after
        // the window it describes had already closed. Idempotent after the first reply of a generation.
        // A TREE IS NOT A RUN'S ANSWER. It arrives between record chunks, often while the run is still
        // in flight, and letting it clear the flag would end "running…" before the run said anything.
        if (e.data.kind !== 'lambda-tree') this.#awaitingRun = false
        onReply(e.data)
      }
    })
  }

  /**
   * Whether a generation has been claimed that no reply has answered yet — which is when the worker's
   * `onExtend` drops a request addressed to the current generation, because `live.gen` is still the
   * previous one or there is no session at all.
   *
   * A SUPERSET OF THE WORKER'S DROP CONDITION RATHER THAN AN EQUALITY, and the difference is stated
   * rather than glossed. The worker sets `live.gen` when it STARTS a run and its first reply follows,
   * so between those two moments the worker would accept an extend this still answers `true` for.
   * That gap is a message queued behind a run already in flight on a single-threaded worker, so being
   * conservative there costs nothing — but the two predicates are not the same one.
   *
   * A WEDGED WORKER HOLDS THIS TRUE FOREVER, AND THAT IS THE HONEST ANSWER: an extend posted to a
   * worker that never answers would not be serviced either.
   */
  get awaitingRun(): boolean {
    return this.#awaitingRun
  }

  /**
   * Claim the next generation, and return it. CALLED AT DISPATCH, NOT AT POST — that separation is
   * the whole point of this method existing.
   *
   * `compile.ts` debounces by `DEBOUNCE_MS` before posting, and `#gen` is the filter that drops replies
   * from a superseded run. A bump in `request` would leave the previous generation current for the
   * entire debounce — and far longer in practice, because a `setTimeout` competes with the worker's
   * frame recording and can be starved for seconds — and a stale `result` arriving in that window would
   * set the UI back to `'idle'` for a program the user had already replaced. Bumping here closes the
   * window at the instant of dispatch instead.
   */
  supersede(): number {
    this.#gen += 1
    // SET AND ANNOUNCED IN THAT ORDER, because the callback repaints and must read the new value.
    this.#awaitingRun = true
    this.#onSupersede()
    return this.#gen
  }

  /**
   * Post the run for `gen`, or do nothing if a later `supersede` has already replaced it.
   *
   * TAKING THE GENERATION RATHER THAN CLAIMING ONE is what makes the debounce self-cancelling: two
   * keystrokes 100 ms apart claim two generations and schedule two timers — but `compile.ts`'s `schedule`
   * calls `clearTimeout` on the previous timer before arming the new one, so the FIRST timer never
   * fires and this guard is unreachable from that call site. It stays anyway, as defence-in-depth: it
   * is the post-side half of the same house pattern the receive-side guard in the constructor above
   * applies, and a future caller that posts without `schedule`'s clearTimeout discipline should not get
   * to skip the generation check because one call site makes it redundant.
   */
  request(
    gen: number,
    src: string,
    encoding: string,
    width: number | null = null,
    clif: Listing | null = null,
    asm: AsmConfig | null = null,
    language: LanguageId = 'redextape',
    currying: Currying = 'curried',
  ): void {
    if (gen !== this.#gen) return
    this.#encodings.set(gen, encoding)
    // A `null` WIDTH IS AUTO, POSTED AS NO `width` KEY, NOT `width: undefined`: an auto request carries none.
    // **NOR A `language` FOR redextape, NOR A `currying` WHEN CURRIED**, for the same reason.
    this.#port.postMessage({
      kind: 'compile',
      gen,
      src,
      encoding,
      ...(width === null ? {} : { width }),
      ...(language === 'redextape' ? {} : { language }),
      ...(currying === 'curried' ? {} : { currying }),
      clif,
      asm,
    })
  }

  /**
   * The encoding the run of `gen` was posted under, `null` for a generation no run was posted for: what a view of
   * that generation's frames reads their fields in. **KEPT PER GENERATION**, not as the last one posted: a session's
   * views show the last answered generation's frames until the one posted after it answers, and a run's bit order
   * is its own encoding's.
   */
  encodingOf(gen: number): string | null {
    return this.#encodings.get(gen) ?? null
  }

  /**
   * Ask for more frames on one leg, at `epoch`, the leg's (`LegState.epoch`). ADDRESSES THE CURRENT GENERATION AND
   * DOES NOT ADVANCE IT: this continues the run already in the worker, and bumping the generation would abandon the
   * very session it is trying to extend.
   */
  extend(leg: Leg, epoch: number): void {
    if (this.#gen === 0) return
    this.#port.postMessage({ kind: 'extend', gen: this.#gen, leg, epoch })
  }

  /**
   * Ask the worker to take one leg back to step 0 and record its first fill again, under `epoch`, the leg's raised
   * one. Not a supersede, for `extend`'s reason: the other legs keep their recordings. Never before the first build.
   */
  rewind(leg: Leg, epoch: number): void {
    if (this.#gen === 0) return
    this.#port.postMessage({ kind: 'rewind', gen: this.#gen, leg, epoch })
  }

  /**
   * Ask the worker to record one leg on under `epoch`, the leg's, to its end or its cap, or with `to` to that step:
   * ⏭'s run, or a link's. Not a supersede, for `extend`'s reason, and never before the first build.
   */
  run(leg: Leg, epoch: number, to: number | null): void {
    if (this.#gen === 0) return
    this.#port.postMessage({ kind: 'run', gen: this.#gen, leg, epoch, to })
  }

  /** Ask the worker to end one leg's `run` where it got to, under `epoch`, the leg's. As `run`, never before a build. */
  stop(leg: Leg, epoch: number): void {
    if (this.#gen === 0) return
    this.#port.postMessage({ kind: 'stop', gen: this.#gen, leg, epoch })
  }

  /**
   * Ask the worker to load `pkg-clif` and record nothing: the page's intent to show a CLIF view. Not a supersede, for
   * `extend`'s reason, and answered by a `clif-load` whatever generation is live.
   */
  clifLoad(): void {
    this.#port.postMessage({ kind: 'clif-load', gen: this.#gen })
  }

  /**
   * Ask the worker to build the live generation's CLIF stepper for `listing` and record it from step 0 under `epoch`,
   * the CLIF leg's raised one, or with `listing` `null` to drop it. Not a supersede, for `rewind`'s reason, and
   * never before the first build.
   */
  clif(listing: Listing | null, epoch: number): void {
    if (this.#gen === 0) return
    this.#port.postMessage({ kind: 'clif', gen: this.#gen, epoch, listing })
  }

  /**
   * Tell the worker where one leg's play head is, under the live generation (`head-report.ts` says when). Not a
   * supersede, for `extend`'s reason, and never before the first build. **NOTHING WHILE IT AWAITS A RUN**: until the
   * new generation answers, the legs hold the frames of the one before, so their heads name steps of another recording.
   */
  head(h: Omit<HeadOf, 'held'>): void {
    if (this.#gen === 0 || this.#awaitingRun) return
    const { leg, epoch, step, playing, shown, oldest } = h
    this.#port.postMessage({ kind: 'head', gen: this.#gen, leg, epoch, step, playing, shown, oldest })
  }

  /** Ask the worker to preload `target`'s asm package (plus Blink on `x86-64`) without building or running. */
  asmLoad(target: McTarget): void {
    this.#port.postMessage({ kind: 'asm-load', target })
  }

  /** Build or drop the live generation's asm listing/stepper for `config` under `epoch`; never before a build. */
  asm(config: AsmConfig | null, epoch: number): void {
    if (this.#gen === 0) return
    this.#port.postMessage({ kind: 'asm', gen: this.#gen, epoch, config })
  }

  /** Ask the worker to load `pkg-llvm` and build nothing: `asmLoad`'s twin. */
  llvmLoad(): void {
    this.#port.postMessage({ kind: 'llvm-load', gen: this.#gen })
  }

  /**
   * Ask for the live generation's LLVM IR module, answered by an `llvm` of this generation. Not a supersede, for
   * `rewind`'s reason, and never before the first build.
   */
  llvmIr(): void {
    if (this.#gen === 0) return
    this.#port.postMessage({ kind: 'llvm', gen: this.#gen })
  }

  /** This client's generation — the one a `lambda-tree` request must carry to be answered. */
  get gen(): number {
    return this.#gen
  }

  /**
   * Ask for the λ tree at `step` (Plan 7 part 4 spec §4.1). Not a supersede: it names the live generation
   * and builds nothing, so it is posted as `extend` is, and never before the first build.
   */
  tree(step: number, budget: number): void {
    if (this.#gen === 0) return
    this.#port.postMessage({ kind: 'lambda-tree', gen: this.#gen, step, budget })
  }
}
