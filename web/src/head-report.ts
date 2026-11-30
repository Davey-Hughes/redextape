/**
 * THE PAGE'S PLAY-HEAD REPORTING (hidden-recording spec §5.7): where each leg's head is, whether ⏵ plays it, whether a
 * view shows it and the oldest step its ring keeps, sent to the worker that records it when one of the first three
 * changed.
 *
 * **`draw()` REPORTS AT ITS FRAME** (spec §11, call 11). The player, the step controls and a link's seek all move a
 * head through `History` and then draw, so every move passes there, and a gesture added later is reported without a
 * post of its own. Many draws in one frame cost one read and at most one post per leg. **A RUN'S START, EACH CHUNK OF
 * A RUN AND A CHUNK THAT MOVES A RING'S OLDEST STEP REPORT AT ONCE** (`sessions.ts`'s `startRun`, `replies.ts`): a
 * tab in the background paints no frame, the worker paces a run to the head it last heard of (spec §5.1), and the λ
 * worker forgets its checkpoints only below an `oldest` a post named (call 26).
 *
 * **IT KEEPS NO GENERATION**, and a post the client drops while it awaits a run counts as made. A compile resets each
 * leg to epoch 0, step 0 and not playing, where the worker starts a leg no head has reached (spec §5.1), so a post
 * left unsaid across a compile only ever leaves out what the worker already assumes. A `shown` left unsaid is safe
 * too: the worker acts on it only with `playing: true`, which a compile clears.
 */

import { LEGS } from './legs'
import type { Leg } from './protocol'
import type { SessionLegs } from './sessions'

/**
 * One leg's head as `headsOf` reads it: the leg's epoch, its `hist.currentStep`, whether ⏵ plays it, whether a view on
 * the page binds it (`LegState.shown`), whether it is the CLIF leg held for a `clif` request (`ClifHold`), and its
 * `hist.oldestStep`.
 */
export type HeadOf = {
  readonly leg: Leg
  readonly epoch: number
  readonly step: number
  readonly playing: boolean
  readonly shown: boolean
  readonly held: boolean
  readonly oldest: number
}

/** Each leg's head in `legs`, as a reporter reads it. */
export function headsOf(legs: SessionLegs): HeadOf[] {
  return LEGS.flatMap((l) => {
    const leg = legs[l]
    if (leg === undefined) return []
    const { epoch, playing, shown, hist } = leg
    const held = leg.clifHold !== undefined
    return [{ leg: l, epoch, step: hist.currentStep, playing, shown, held, oldest: hist.oldestStep }]
  })
}

/**
 * A reporter posting through `post`. `report` asks for one animation frame however often it is called before it, and at
 * that frame reads the heads and posts each leg whose epoch, step, `playing` or `shown` differs from its last post,
 * every leg the first time; `now` reads and posts by that rule at once. **A CHANGE OF `oldest` ALONE POSTS NOTHING**:
 * one that lags keeps more checkpoints, never fewer (spec §5.5), and the next post carries it.
 *
 * **A HELD LEG POSTS NOTHING AND KEEPS ITS LAST POST** (spec §11, call 21): its ring is the replaced recording's, so
 * its head would name a step of the other listing; after the hold it is compared with that post.
 *
 * `frame` IS INJECTABLE SO A NODE TEST CAN DRIVE THE CLOCK BY HAND, as `player.ts`'s is; the app passes nothing and
 * gets `requestAnimationFrame`, which a tab in the background does not fire.
 */
export function createHeadReporter(deps: {
  post(head: Omit<HeadOf, 'held'>): void
  frame?: (cb: () => void) => void
}): { report(read: () => readonly HeadOf[]): void; now(read: () => readonly HeadOf[]): void } {
  const frame = deps.frame ?? ((cb: () => void) => void requestAnimationFrame(() => cb()))
  const last = new Map<Leg, Omit<HeadOf, 'held'>>()
  let asked = false
  let latest: () => readonly HeadOf[] = () => []
  const now = (read: () => readonly HeadOf[]): void => {
    for (const h of read()) {
      if (h.held) continue
      const was = last.get(h.leg)
      if (
        was !== undefined &&
        was.epoch === h.epoch &&
        was.step === h.step &&
        was.playing === h.playing &&
        was.shown === h.shown
      ) {
        continue
      }
      const head = { leg: h.leg, epoch: h.epoch, step: h.step, playing: h.playing, shown: h.shown, oldest: h.oldest }
      last.set(h.leg, head)
      deps.post(head)
    }
  }
  return {
    report(read) {
      latest = read
      if (asked) return
      asked = true
      frame(() => {
        asked = false
        now(latest)
      })
    },
    now,
  }
}
