import type { LlvmAnswer, LlvmShown } from './llvm-view'
import type { ClifLoad, RunReply } from './protocol'
import type { SessionId } from './session-client'
import type { LlvmListing } from './types'

/** What the store asks a session's worker for (its `SessionClient`'s): its generation, a load, and an answer. */
export type LlvmPort = {
  gen(session: SessionId): number
  load(session: SessionId): void
  ask(session: SessionId): void
}

/**
 * The page's LLVM IR modules, one per session an llvm view shows: where each session worker's `pkg-llvm` load stands,
 * and the answer for each session's last compiled generation, shared by every llvm view of that session.
 *
 * **BY SESSION**, since each session has a worker of its own, which loads the package for itself and answers for its
 * own program. **ONE ASK PER COMPILED GENERATION**, since every view wants its answer on every frame, **AND ONLY ONCE
 * THE PACKAGE IS IN**: an ask made before a load that fails would stay made and unanswered, and Retry, which loads
 * again, would find it made and never ask.
 */
export class LlvmIr {
  #port: LlvmPort
  #load = new Map<SessionId, ClifLoad>()
  /** The generation each session's last `compiled` was for: the one its worker holds a session of. */
  #compiled = new Map<SessionId, number>()
  /** Of `#compiled` alone: each session asked, and its answer, `null` until it comes. */
  #answers = new Map<SessionId, LlvmAnswer | null>()
  /** Each session's module of an earlier generation, which its views show, held, until `#answers` has one: `shown`. */
  #held = new Map<SessionId, LlvmListing>()

  constructor(port: LlvmPort) {
    this.#port = port
  }

  /** Where `session`'s worker's `pkg-llvm` load stands. */
  load(session: SessionId): ClifLoad {
    return this.#load.get(session) ?? 'idle'
  }

  /**
   * The intent to show an llvm view of `session`: its worker fetches the package, once. **`loading` ONLY AS THE LOAD
   * IS POSTED**, which the worker always answers with an `llvm-load`.
   */
  intent(session: SessionId): void {
    if (this.load(session) !== 'idle') return
    this.#load.set(session, 'loading')
    this.#port.load(session)
  }

  /** `session`'s last compiled generation's answer, or `null` while it has none. */
  answer(session: SessionId): LlvmAnswer | null {
    return this.#answers.get(session) ?? null
  }

  /** What `session`'s llvm views show: `answer`, or while it is `null`, the module held across a recompile, if any. */
  shown(session: SessionId): LlvmShown {
    const held = this.#held.get(session)
    return this.answer(session) ?? (held === undefined ? null : { held })
  }

  /**
   * Fetch the package if it is not, and once it is in, ask for `session`'s last compiled generation's module, unless it
   * has been asked for. **NOT WHILE A KEYSTROKE'S GENERATION WAITS FOR ITS `compiled`**: the worker, which may hold no
   * session of it yet, answers nothing for it, and an ask made is not made again.
   */
  want(session: SessionId): void {
    this.intent(session)
    const gen = this.#compiled.get(session) ?? 0
    if (gen === 0 || gen !== this.#port.gen(session) || this.load(session) !== 'ready') return
    if (this.#answers.has(session)) return
    this.#answers.set(session, null)
    this.#port.ask(session)
  }

  /** After a failed load: fetch the package again. */
  retry(session: SessionId): void {
    if (this.load(session) !== 'failed') return
    this.#load.set(session, 'loading')
    this.#port.load(session)
  }

  /**
   * `session`'s `compiled` for `gen`, and whether its rxm leg can run, or with `gen` 0 its `no-session` or
   * `worker-error`: from now its worker answers that generation's ask, and an older answer goes.
   *
   * **ITS MODULE IS HELD ACROSS THE RECOMPILE** (LLVM IR view design §4, *Across a recompile*), or the one already
   * held stays, **ONLY WHERE AN ANSWER CAN REPLACE IT**: not at generation 0, which has no session, nor while the rxm
   * leg cannot run, which the worker answers nothing for. Held there, a module of a program the page no longer runs
   * would stay on the views until the next compile. Where one can, it comes once a view asks, so with no llvm view on
   * the page the module stays held through every compile until one does. A refusal or a trap is not held: the views
   * say the module is being written, as they would with none.
   */
  compiled(session: SessionId, gen: number, rxmRuns: boolean): void {
    const was = this.#answers.get(session)
    if (gen === 0 || !rxmRuns) this.#held.delete(session)
    else if (was !== undefined && was !== null && 'ir' in was) this.#held.set(session, was.ir)
    this.#compiled.set(session, gen)
    this.#answers.delete(session)
  }

  /** An `llvm-load`'s state. */
  loaded(session: SessionId, state: 'loading' | 'ready' | 'failed'): void {
    this.#load.set(session, state)
  }

  /** An `llvm`'s answer, kept while its generation is `session`'s last compiled, in place of a held module. */
  answered(session: SessionId, reply: Extract<RunReply, { kind: 'llvm' }>): void {
    if (reply.gen !== (this.#compiled.get(session) ?? 0)) return
    this.#answers.set(session, answerOf(reply))
    this.#held.delete(session)
  }
}

/** What an `llvm` reply says, as the view shows it. */
function answerOf(reply: Extract<RunReply, { kind: 'llvm' }>): LlvmAnswer {
  if (reply.ir !== null) return { ir: reply.ir }
  return reply.trapped ? { trapped: reply.error ?? '' } : { declined: reply.error ?? '' }
}
