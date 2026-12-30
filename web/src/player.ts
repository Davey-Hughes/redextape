/**
 * THE PLAYER — one `requestAnimationFrame` loop over every playing leg, at the workspace's one speed
 * (Plan 7 part 2 spec §8).
 *
 * **ONE FRAME LOOP RATHER THAN A `setInterval` PER LEG, AND THE REASON IS THE SPEEDS, NOT TIDINESS.** An
 * interval cannot step faster than the display paints, so rates above 60/s take several steps per frame and
 * paint once — `advance` is that arithmetic, kept pure so a node test can hold it.
 *
 * **THE FLAG ON THE LEG IS THE TRUTH, AND THE PLAYER ONLY FOLLOWS IT.** `LegState.playing` is what the step
 * control reads to show `⏸`; `sessions.ts`'s `resetLegs` clears it when a recompile replaces the history, and
 * `replies.ts` does when a reply drops the leg's stepper. The player therefore checks the flag on every frame
 * and lets go of a leg whose flag something else cleared, rather than keeping a second copy of "is this
 * playing" that could disagree.
 *
 * Play walks recorded frames and asks the worker for nothing: its `head` reports are what the worker follows, and one
 * from a leg that plays and is shown makes the worker raise a cap the leg reaches (hidden-recording spec §5.1). **IT
 * HOLDS, STILL PLAYING, WHERE A NEXT FRAME IS TO COME**: at the frontier of a leg still recording, `done` null, at a
 * `capped` one while a view shows the leg, and on a ring a rewind emptied, which plays on from step 0. At any other
 * frontier it stops, a `capped` one no view shows among them, so that its view comes back on the stop (spec §5.7).
 */

import type { RecordEnd } from './protocol'

/**
 * The longest frame the player honours, in milliseconds. A tab in the background gets no frames, and the
 * first one back can report seconds of elapsed time; without a clamp, 5,000/s would jump thousands of steps
 * in one paint.
 */
export const MAX_FRAME_MS = 100

/**
 * How many steps one frame takes, and the fraction left over for the next.
 *
 * **THE FRACTION IS CARRIED, NOT DROPPED.** At 8/s a 60 Hz frame is worth 0.13 of a step; rounding each frame
 * would take none, ever.
 */
export function advance(carry: number, speed: number, elapsedMs: number): { steps: number; carry: number } {
  const total = carry + (speed * Math.min(elapsedMs, MAX_FRAME_MS)) / 1000
  const steps = Math.floor(total)
  return { steps, carry: total - steps }
}

/**
 * What the player needs of a leg: its flag, how its recording stopped, whether a view shows it, and a history it can
 * step forward and count. `LegState` is one.
 */
export type Playable = {
  playing: boolean
  readonly done: RecordEnd | null
  readonly shown: boolean
  readonly hist: { readonly length: number; forward(): boolean }
}

export type Player = {
  /**
   * Start `leg` playing, or stop it if it is playing — the play button's one gesture. A play started takes `step` as one
   * step of it, which says whether it moved: over a setup, for a view that goes over setups.
   */
  toggle(leg: Playable, step?: () => boolean): void
}

/**
 * Build the player.
 *
 * `frame` IS INJECTABLE SO A NODE TEST CAN DRIVE THE CLOCK BY HAND; the app passes nothing and gets
 * `requestAnimationFrame`. `speed` IS A THUNK, read on every frame, so a speed change takes effect on the
 * next paint without the player being told.
 */
export function createPlayer(deps: {
  speed(): number
  draw(): void
  frame?: (cb: (now: number) => void) => void
}): Player {
  const frame = deps.frame ?? ((cb: (now: number) => void) => void requestAnimationFrame(cb))
  const plays = new Map<Playable, { carry: number; readonly step: () => boolean }>()
  let last: number | null = null
  let scheduled = false

  const schedule = (): void => {
    if (scheduled) return
    scheduled = true
    frame(tick)
  }

  function tick(now: number): void {
    scheduled = false
    const elapsed = last === null ? 0 : now - last
    last = now
    let changed = false
    for (const [leg, play] of plays) {
      if (!leg.playing) {
        plays.delete(leg)
        continue
      }
      if (leg.hist.length === 0) continue
      const { steps, carry } = advance(play.carry, deps.speed(), elapsed)
      play.carry = carry
      for (let i = 0; i < steps; i++) {
        if (play.step()) {
          changed = true
          continue
        }
        // HELD WITH ITS CARRY DROPPED, so that it steps on at its own speed from the frame that comes.
        if (leg.done === null || (leg.done === 'capped' && leg.shown)) {
          play.carry = 0
          break
        }
        leg.playing = false
        plays.delete(leg)
        changed = true
        break
      }
    }
    if (changed) deps.draw()
    if (plays.size > 0) schedule()
    else last = null
  }

  return {
    toggle(leg: Playable, step: () => boolean = () => leg.hist.forward()): void {
      if (leg.playing) {
        leg.playing = false
        plays.delete(leg)
        return
      }
      leg.playing = true
      plays.set(leg, { carry: 0, step })
      schedule()
    },
  }
}
