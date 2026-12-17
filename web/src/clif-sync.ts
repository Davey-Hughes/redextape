import type { Listing } from './protocol'

/**
 * What the session worker has been told about the CLIF leg for this generation, and when to tell it again.
 *
 * **NOTHING IS POSTED WHILE A RUN IS AWAITED**, from the moment it is scheduled to its `compiled` or `no-session`. The
 * worker drops a `clif` request until the run it names has replaced the live session, and the run's `compiled`
 * resets the CLIF leg's epoch to 0, below any epoch a request posted before it would have raised. A run carries the
 * listing shown when it is posted, so a view shown inside the debounce needs no request at all, and one shown while
 * the run is in flight is asked for once its reply has come.
 *
 * **ONE POST PER CHANGE**: `post` is called only with a listing other than the last one the worker was told, by a run
 * or by a post, except on `retry`, which asks again for what is wanted after a load that failed.
 */
export class ClifSync<T = Listing> {
  readonly #post: (wanted: T | null) => void
  readonly #equal: (a: T | null, b: T | null) => boolean
  /** The config/listing the worker was last told of, by the run or by a post since; `null` for none shown. */
  #sent: T | null = null
  /** The config/listing the page shows now, `null` for none. */
  #wanted: T | null = null
  /** Whether a run is scheduled or in flight whose `compiled` or `no-session` has not come. */
  #awaiting = false

  constructor(post: (wanted: T | null) => void, equal: (a: T | null, b: T | null) => boolean = (a, b) => a === b) {
    this.#post = post
    this.#equal = equal
  }

  /**
   * A run is scheduled: nothing is posted until its reply, since the run will carry the value shown when it posts.
   */
  scheduled(): void {
    this.#awaiting = true
  }

  /**
   * A run carrying `wanted` was posted: nothing is posted until its reply. **WHAT IT CARRIES IS WHAT THE PAGE SHOWS**,
   * read as it is posted: a program put in the editor brings its listing with it, and a pick calls no `want` for it.
   */
  ran(wanted: T | null): void {
    this.#awaiting = true
    this.#sent = wanted
    this.#wanted = wanted
  }

  /** The run's `compiled` or `no-session` came: posts what is wanted if the run carried something else. */
  settled(): void {
    this.#awaiting = false
    if (!this.#equal(this.#wanted, this.#sent)) this.#send(this.#wanted)
  }

  /** Posts when `wanted` differs from what was sent and no run is awaited. */
  want(wanted: T | null): void {
    this.#wanted = wanted
    if (!this.#awaiting && !this.#equal(wanted, this.#sent)) this.#send(wanted)
  }

  /** Posts what is wanted again; nothing while a run is awaited or nothing is wanted. */
  retry(): void {
    if (!this.#awaiting && this.#wanted !== null) this.#send(this.#wanted)
  }

  #send(wanted: T | null): void {
    this.#sent = wanted
    this.#post(wanted)
  }
}
