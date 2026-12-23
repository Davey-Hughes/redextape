/**
 * The session worker's one-occupant rule: what the worker does before it builds anything, and what a recording may
 * step. **HERE AND NOT IN `session-worker.ts`**, for the reason `streams.ts`'s module doc gives: the coverage gate
 * cannot see the worker. What touches the worker's state or a wasm handle stays there and is passed in.
 * `tests/node/claim.test.ts` holds the order.
 */

/** What claiming the thread touches in the worker. */
export type Claim = {
  /** The wasm module's `init`. */
  readonly ready: Promise<unknown>
  /** Empty the occupant, then free its handles. */
  dropLive(): void
  /** Hand every leg's books to the new build: the stream engine's, each leg's epoch at 0 (`Streams.reset`). */
  resetBooks(): void
  /** Forget the legs the last `result` posted and the parts held before the first. */
  forgetResult(): void
}

/**
 * The one reset before a build: wait for the module, drop the occupant, reset the books, forget the result parts.
 *
 * **THE OCCUPANT IS DROPPED BEFORE ANYTHING NEW IS BUILT**, so the window with two sessions alive on this thread
 * is zero rather than bounded (5d-i design §4.2): the property that makes one worker per session safe. Every build
 * calls this first. **THE BOOKS ARE RESET BEFORE ANYTHING IS BUILT**: a fill of the dropped generation that a request
 * still awaits is let go with no `result`, and every epoch is the new build's 0.
 *
 * **THE OCCUPANT IS ONE SESSION AND THE STEPPERS BUILT FROM IT**, one for each CLIF key and each x86-64 asm key: each
 * is built from what that session's `clifInputFor` answers and lives no longer than the session does.
 */
export async function claimLive(claim: Claim): Promise<void> {
  await claim.ready
  claim.dropLive()
  claim.resetBooks()
  claim.forgetResult()
}

/** The worker's one occupant: its session, with the generation that built it (a worker's own type may add fields). */
export type Occupant<S> = { gen: number; session: S }

/**
 * What a recording may step for `gen`: the session `gen` built, else `null`. **A STALE GENERATION ANSWERS `null`**:
 * a chunk can run after a newer build replaced its session, and it must stop rather than step the new one.
 */
export function liveHandle<S>(live: Occupant<S> | null, gen: number): S | null {
  return live?.gen === gen ? live.session : null
}
