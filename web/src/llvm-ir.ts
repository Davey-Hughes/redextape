import type { LegKey } from './flag-keys'
import type { LlvmAnswer, LlvmShown } from './llvm-view'
import type { ClifLoad, RunReply } from './protocol'
import type { LlvmListing } from './types'

/** What the store asks the program's worker for (its `SessionClient`'s): its generation, a load, and an answer. */
export type LlvmPort = {
  gen(): number
  load(): void
  ask(rxmKey: LegKey, flags: string): void
}

type LlvmEntry = {
  /** Of `#compiled` alone: `undefined` until asked, then the answer, `null` until it comes. */
  answer: LlvmAnswer | null | undefined
  /** The module of an earlier generation, which the views show, held, until `answer` is one. */
  held: LlvmListing | undefined
}

/**
 * The program's LLVM IR modules keyed per `rxmKey`: where the worker's `pkg-llvm` load stands, and each key's answer
 * and held module for the last compiled generation.
 *
 * **ONE ASK PER `(rxmKey, compiled generation)`**, since every view wants its answer on every frame, **AND ONLY ONCE
 * THE PACKAGE IS IN**: an ask made before a load that fails would stay made and unanswered, and Retry, which loads
 * again, would find it made and never ask.
 */
export class LlvmIr {
  #port: LlvmPort
  #load: ClifLoad = 'idle'
  /** The generation the last `compiled` was for: the one the worker holds a session of. */
  #compiled = 0
  #entries = new Map<LegKey, LlvmEntry>()

  constructor(port: LlvmPort) {
    this.#port = port
  }

  /** Where the worker's `pkg-llvm` load stands. */
  load(): ClifLoad {
    return this.#load
  }

  /**
   * The intent to show an llvm view: the worker fetches the package, once. **`loading` ONLY AS THE LOAD IS POSTED**,
   * which the worker always answers with an `llvm-load`.
   */
  intent(): void {
    if (this.#load !== 'idle') return
    this.#load = 'loading'
    this.#port.load()
  }

  /** The last compiled generation's answer for `rxmKey`, or `null` while it has none. */
  answer(rxmKey: LegKey): LlvmAnswer | null {
    return this.#entries.get(rxmKey)?.answer ?? null
  }

  /** What an llvm view on `rxmKey` shows: `answer`, or while it is `null`, the module held across a recompile. */
  shown(rxmKey: LegKey): LlvmShown {
    const held = this.#entries.get(rxmKey)?.held
    return this.answer(rxmKey) ?? (held === undefined ? null : { held })
  }

  /**
   * Fetch the package if it is not, and once it is in, ask for `rxmKey`'s module for the last compiled generation,
   * unless already asked. **NOT WHILE A KEYSTROKE'S GENERATION WAITS FOR ITS `compiled`**: the worker, which may hold
   * no session of it yet, answers nothing for it, and an ask made is not made again.
   */
  want(rxmKey: LegKey, flags: string): void {
    this.intent()
    const gen = this.#compiled
    if (gen === 0 || gen !== this.#port.gen() || this.#load !== 'ready') return
    let entry = this.#entries.get(rxmKey)
    if (entry?.answer !== undefined) return
    if (entry === undefined) {
      entry = { answer: null, held: undefined }
      this.#entries.set(rxmKey, entry)
    } else {
      entry.answer = null
    }
    this.#port.ask(rxmKey, flags)
  }

  /**
   * The ask for `rxmKey` was dropped, and the worker answers no ask it was told to drop, so `want` is to ask again.
   * What is held stays, and so does an answer that came first; one still on its way is taken as any other.
   */
  unask(rxmKey: LegKey): void {
    const entry = this.#entries.get(rxmKey)
    if (entry?.answer === null) entry.answer = undefined
  }

  /** After a failed load: fetch the package again. */
  retry(): void {
    if (this.#load !== 'failed') return
    this.#load = 'loading'
    this.#port.load()
  }

  /**
   * The `compiled` for `gen`, and whether each `rxmKey`'s rxm leg can run, or with `gen` 0 a `no-session` or
   * `worker-error`: from now the worker answers that generation's asks, and an older answer goes.
   *
   * **A KEY'S MODULE IS HELD ACROSS THE RECOMPILE** (LLVM IR view design §4, *Across a recompile*), or the one already
   * held stays, **ONLY WHERE AN ANSWER CAN REPLACE IT**: not at generation 0, which has no session, nor while the key's
   * rxm leg cannot run. Held there, a module of a program the page no longer runs would stay on the views until the
   * next compile. A refusal or a trap is not held: the views say the module is being written, as they would with none.
   */
  compiled(gen: number, rxmRuns: ReadonlyMap<LegKey, boolean>): void {
    for (const [key, entry] of [...this.#entries]) {
      const was = entry.answer
      if (gen === 0 || rxmRuns.get(key) !== true) {
        this.#entries.delete(key)
        continue
      }
      if (was !== undefined && was !== null && 'ir' in was) entry.held = was.ir
      entry.answer = undefined
    }
    this.#compiled = gen
  }

  /** An `llvm-load`'s state. */
  loaded(state: 'loading' | 'ready' | 'failed'): void {
    this.#load = state
  }

  /** An `llvm`'s answer, kept for `reply.key` while its generation is the last compiled, replacing any held module. */
  answered(reply: Extract<RunReply, { kind: 'llvm' }>): void {
    if (reply.gen !== this.#compiled) return
    this.#entries.set(reply.key, { answer: answerOf(reply), held: undefined })
  }

  /** Forget `rxmKey`'s cached answer and held module when no pane binds it. */
  drop(rxmKey: LegKey): void {
    this.#entries.delete(rxmKey)
  }
}

/** What an `llvm` reply says, as the view shows it. */
function answerOf(reply: Extract<RunReply, { kind: 'llvm' }>): LlvmAnswer {
  if (reply.ir !== null) return { ir: reply.ir }
  return reply.trapped ? { trapped: reply.error ?? '' } : { declined: reply.error ?? '' }
}
