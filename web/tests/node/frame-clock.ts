/**
 * A frame scheduler a test drives by hand, in the place of `requestAnimationFrame`: `run(t)` fires every queued
 * callback at time `t`, and `pending` counts the callbacks queued for the next frame. **A CALLBACK QUEUED WHILE `run`
 * FIRES OTHERS WAITS FOR THE NEXT `run`**, as a frame requested during a paint waits for the next paint.
 */
export function clock() {
  let queued: ((now: number) => void)[] = []
  return {
    frame: (cb: (now: number) => void) => {
      queued.push(cb)
    },
    run(t: number) {
      const now = queued
      queued = []
      for (const cb of now) cb(t)
    },
    get pending() {
      return queued.length
    },
  }
}
