import type { LegKey } from './flag-keys'

/** Callbacks and optional value equality for `LegSync`. */
export type LegSyncPorts<T> = {
  readonly ensure: (key: LegKey, value: T) => void
  readonly drop: (key: LegKey) => void
  readonly equal?: (a: T, b: T) => boolean
}

/**
 * What the session worker has been told of a view's leg keys for this generation, and when to tell it again.
 *
 * **NOTHING IS SENT WHILE A RUN IS AWAITED**, from the moment it is scheduled to its `compiled` or `no-session`. The
 * worker drops an `ensure-leg` until the run it names has replaced the live session, and the run's `compiled` resets
 * each leg's epoch to 0, below any epoch a request sent before it would have raised. A run carries what the page shows
 * when it is posted, so a view shown inside the debounce needs no request at all, and one shown while the run is in
 * flight is asked for once its reply has come.
 *
 * **ONE SEND PER CHANGE**, except on `retry`, which asks again for what is wanted after a load that failed; and a key
 * gone is dropped before a new one is ensured, so that a listing switch finds the leg it replaces still under its key.
 */
export class LegSync<T> {
  readonly #ensure: (key: LegKey, value: T) => void
  readonly #drop: (key: LegKey) => void
  readonly #equal: (a: T, b: T) => boolean
  /** What the worker was last told of, by the run or by a send since. */
  #sent = new Map<LegKey, T>()
  /** What the page shows now. */
  #wanted = new Map<LegKey, T>()
  /** Whether a run is scheduled or in flight whose `compiled` or `no-session` has not come. */
  #awaiting = false

  constructor(ports: LegSyncPorts<T>) {
    this.#ensure = ports.ensure
    this.#drop = ports.drop
    this.#equal = ports.equal ?? ((a, b) => a === b)
  }

  /** A run is scheduled: nothing is sent until its reply, since the run will carry what the page shows as it posts. */
  scheduled(): void {
    this.#awaiting = true
  }

  /**
   * A compile carrying `sent` was posted: keep deferring until `settled`. **WHAT IT CARRIES IS WHAT THE PAGE SHOWS**,
   * read as it is posted: a program put in the editor brings its listing with it, and a pick calls no `want` for it.
   */
  ran(sent: ReadonlyMap<LegKey, T>): void {
    this.#awaiting = true
    this.#sent = new Map(sent)
    this.#wanted = new Map(sent)
  }

  /** The compile answered: flush any diff between what was wanted and what the compile carried. */
  settled(): void {
    this.#awaiting = false
    this.#flush()
  }

  /** Update the desired key map and flush immediately unless a compile is awaited. */
  want(wanted: ReadonlyMap<LegKey, T>): void {
    this.#wanted = new Map(wanted)
    if (!this.#awaiting) this.#flush()
  }

  /** Re-fire `ensure` for every wanted key, unless a compile is awaited. */
  retry(): void {
    if (this.#awaiting) return
    for (const [key, value] of this.#wanted) {
      this.#sent.set(key, value)
      this.#ensure(key, value)
    }
  }

  #flush(): void {
    for (const key of [...this.#sent.keys()]) {
      if (!this.#wanted.has(key)) {
        this.#sent.delete(key)
        this.#drop(key)
      }
    }
    for (const [key, value] of this.#wanted) {
      const prev = this.#sent.get(key)
      if (prev === undefined || !this.#equal(prev, value)) {
        this.#sent.set(key, value)
        this.#ensure(key, value)
      }
    }
  }
}
