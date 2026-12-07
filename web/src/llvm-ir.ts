import type { LlvmAnswer, LlvmShown } from './llvm-view'
import type { ClifLoad, RunReply } from './protocol'
import type { LlvmListing } from './types'

/** What the store asks the program's worker for (its `SessionClient`'s): its generation, a load, and an answer. */
export type LlvmPort = {
  gen(): number
  load(): void
  ask(): void
}

/**
 * The program's LLVM IR module: where its worker's `pkg-llvm` load stands, and the answer for its last compiled
 * generation, shared by every llvm view.
 *
 * **ONE ASK PER COMPILED GENERATION**, since every view wants its answer on every frame, **AND ONLY ONCE THE PACKAGE IS
 * IN**: an ask made before a load that fails would stay made and unanswered, and Retry, which loads again, would find
 * it made and never ask.
 */
export class LlvmIr {
  #port: LlvmPort
  #load: ClifLoad = 'idle'
  /** The generation the last `compiled` was for: the one the worker holds a session of. */
  #compiled = 0
  /** Of `#compiled` alone: `undefined` until asked, then the answer, `null` until it comes. */
  #answer: LlvmAnswer | null | undefined
  /** The module of an earlier generation, which the views show, held, until `#answer` is one: `shown`. */
  #held: LlvmListing | undefined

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

  /** The last compiled generation's answer, or `null` while it has none. */
  answer(): LlvmAnswer | null {
    return this.#answer ?? null
  }

  /** What the llvm views show: `answer`, or while it is `null`, the module held across a recompile, if any. */
  shown(): LlvmShown {
    return this.answer() ?? (this.#held === undefined ? null : { held: this.#held })
  }

  /**
   * Fetch the package if it is not, and once it is in, ask for the last compiled generation's module, unless it has
   * been asked for. **NOT WHILE A KEYSTROKE'S GENERATION WAITS FOR ITS `compiled`**: the worker, which may hold no
   * session of it yet, answers nothing for it, and an ask made is not made again.
   */
  want(): void {
    this.intent()
    const gen = this.#compiled
    if (gen === 0 || gen !== this.#port.gen() || this.#load !== 'ready') return
    if (this.#answer !== undefined) return
    this.#answer = null
    this.#port.ask()
  }

  /** After a failed load: fetch the package again. */
  retry(): void {
    if (this.#load !== 'failed') return
    this.#load = 'loading'
    this.#port.load()
  }

  /**
   * The `compiled` for `gen`, and whether its rxm leg can run, or with `gen` 0 a `no-session` or `worker-error`: from
   * now the worker answers that generation's ask, and an older answer goes.
   *
   * **ITS MODULE IS HELD ACROSS THE RECOMPILE** (LLVM IR view design §4, *Across a recompile*), or the one already
   * held stays, **ONLY WHERE AN ANSWER CAN REPLACE IT**: not at generation 0, which has no session, nor while the rxm
   * leg cannot run, which the worker answers nothing for. Held there, a module of a program the page no longer runs
   * would stay on the views until the next compile. Where one can, it comes once a view asks, so with no llvm view on
   * the page the module stays held through every compile until one does. A refusal or a trap is not held: the views
   * say the module is being written, as they would with none.
   */
  compiled(gen: number, rxmRuns: boolean): void {
    const was = this.#answer
    if (gen === 0 || !rxmRuns) this.#held = undefined
    else if (was !== undefined && was !== null && 'ir' in was) this.#held = was.ir
    this.#compiled = gen
    this.#answer = undefined
  }

  /** An `llvm-load`'s state. */
  loaded(state: 'loading' | 'ready' | 'failed'): void {
    this.#load = state
  }

  /** An `llvm`'s answer, kept while its generation is the last compiled, in place of a held module. */
  answered(reply: Extract<RunReply, { kind: 'llvm' }>): void {
    if (reply.gen !== this.#compiled) return
    this.#answer = answerOf(reply)
    this.#held = undefined
  }
}

/** What an `llvm` reply says, as the view shows it. */
function answerOf(reply: Extract<RunReply, { kind: 'llvm' }>): LlvmAnswer {
  if (reply.ir !== null) return { ir: reply.ir }
  return reply.trapped ? { trapped: reply.error ?? '' } : { declined: reply.error ?? '' }
}
