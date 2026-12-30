import { describe, expect, it } from 'vitest'
import { History } from '../../src/history'
import { advance, createPlayer, MAX_FRAME_MS, type Playable } from '../../src/player'
import type { RecordEnd } from '../../src/protocol'
import { SPEEDS } from '../../src/workspace'
import { clock } from './frame-clock'

/**
 * A leg whose history holds `length` frames, with `frames` steps left to take, whose recording stopped `done`, shown by
 * a view unless `shown` says not. An empty one takes none, as a `History` with no frames does not. **SHOWN BY DEFAULT**,
 * so that every stop below is a shown leg's, which only a `capped` frontier holds.
 */
const leg = (
  frames: number,
  length = frames + 1,
  done: RecordEnd | null = 'ended',
  shown = true,
): Playable & { taken: number; frames: number; hist: { length: number; forward(): boolean } } => {
  const l = {
    playing: false,
    done,
    shown,
    taken: 0,
    frames,
    hist: {
      length,
      forward: (): boolean => {
        if (l.hist.length === 0 || l.taken >= l.frames) return false
        l.taken += 1
        return true
      },
    },
  }
  return l
}

describe('advance', () => {
  it('takes at most one step per 60 Hz frame at 60/s and below', () => {
    for (const speed of SPEEDS.filter((s) => s <= 60)) {
      let carry = 0
      for (let i = 0; i < 600; i++) {
        const r = advance(carry, speed, 1000 / 60)
        expect(r.steps).toBeLessThanOrEqual(1)
        carry = r.carry
      }
    }
  })

  it('totals floor(speed × elapsed) over unclamped frames at every ladder value', () => {
    for (const speed of SPEEDS) {
      let carry = 0
      let total = 0
      const frames = [16, 17, 16, 33, 8, 50, 16, 17]
      for (const ms of frames) {
        const r = advance(carry, speed, ms)
        total += r.steps
        carry = r.carry
      }
      const elapsed = frames.reduce((a, b) => a + b, 0)
      // A floating-point carry may land one step short of the exact floor, never over it.
      expect(total).toBeLessThanOrEqual(Math.floor((speed * elapsed) / 1000))
      expect(total).toBeGreaterThanOrEqual(Math.floor((speed * elapsed) / 1000) - 1)
    }
  })

  it('clamps a long frame, so a tab back from the background does not jump', () => {
    expect(advance(0, 5000, 10_000).steps).toBe((5000 * MAX_FRAME_MS) / 1000)
  })
})

describe('createPlayer', () => {
  it('toggles a leg on and off, and draws while it moves', () => {
    const c = clock()
    let draws = 0
    const p = createPlayer({ speed: () => 60, draw: () => draws++, frame: c.frame })
    const l = leg(100)
    p.toggle(l)
    expect(l.playing).toBe(true)
    c.run(0)
    c.run(1000 / 60)
    c.run(2000 / 60)
    expect(l.taken).toBeGreaterThanOrEqual(1)
    expect(draws).toBeGreaterThanOrEqual(1)
    p.toggle(l)
    expect(l.playing).toBe(false)

    // **A LEG STARTED AGAIN BEGINS FROM A FRESH CLOCK, NOT A STALE ONE.** `tick` clears `last` when it
    // runs out of legs, so the first frame after an idle spell is worth no elapsed time at all. Without
    // it that frame is worth the whole pause — bounded by the 100 ms clamp, which is a bound and not an
    // answer: at 5,000/s it is still 500 steps for a pause the user spent reading.
    //
    // THE PENDING FRAME IS DRAINED FIRST: the run above left one queued, and it is the one that finds
    // `carries` empty and clears `last`.
    c.run(100)
    expect(c.pending).toBe(0)
    const taken = l.taken
    p.toggle(l)
    c.run(10_000)
    expect(l.taken).toBe(taken)
  })

  /**
   * **ONE DRAW PER FRAME, AND NONE WHEN NOTHING MOVED.** A `setInterval` could not step faster than the
   * display paints; this loop takes as many steps as the speed asks for and repaints once. Asserted as an
   * exact count, because `toBeGreaterThanOrEqual(1)` is satisfied by a draw per STEP (500 repaints in one
   * frame at 5,000/s) and by a draw on a frame where nothing happened.
   */
  it('stops at the frontier of an ended leg, drawing once for the frame and not again', () => {
    const c = clock()
    let draws = 0
    const p = createPlayer({ speed: () => 5000, draw: () => draws++, frame: c.frame })
    const l = leg(3)
    p.toggle(l)
    c.run(0)
    c.run(100)
    expect(l.taken).toBe(3)
    expect(l.playing).toBe(false)
    expect(draws).toBe(1)
    expect(c.pending).toBe(0)
  })

  it('does not draw a frame in which no leg moved', () => {
    const c = clock()
    let draws = 0
    const p = createPlayer({ speed: () => 1, draw: () => draws++, frame: c.frame })
    const l = leg(100)
    p.toggle(l)
    c.run(0)
    // AT 1/s A 16 ms FRAME IS WORTH 0.016 OF A STEP: nothing moves, so nothing is repainted.
    c.run(16)
    expect(l.taken).toBe(0)
    expect(draws).toBe(0)
  })

  /**
   * **ONE LOOP OVER EVERY PLAYING LEG, WHICH IS THE MODULE'S HEADLINE SENTENCE.** `schedule`'s
   * `scheduled` guard is what makes it one: without it, two legs started in the same frame queue two
   * callbacks, each advances both legs, and each draws.
   */
  it('runs one loop for two playing legs, and draws once for both', () => {
    const c = clock()
    let draws = 0
    const p = createPlayer({ speed: () => 60, draw: () => draws++, frame: c.frame })
    const a = leg(100)
    const b = leg(100)
    p.toggle(a)
    p.toggle(b)
    expect(c.pending).toBe(1)
    c.run(0)
    c.run(1000 / 60)
    expect(a.taken).toBe(1)
    expect(b.taken).toBe(1)
    expect(draws).toBe(1)
  })

  /**
   * **A PLAYING LEG WHOSE RING A REWIND EMPTIED PLAYS ON FROM STEP 0**: it holds through every frame until its first
   * frames come, still playing and drawing nothing, rather than stopping as at its frontier.
   */
  it('holds a playing leg whose history is empty, and steps it on once a frame arrives', () => {
    const c = clock()
    let draws = 0
    const p = createPlayer({ speed: () => 60, draw: () => draws++, frame: c.frame })
    const l = leg(100, 0)
    p.toggle(l)
    c.run(0)
    c.run(100)
    c.run(200)
    expect({ taken: l.taken, playing: l.playing, draws, pending: c.pending }).toEqual({
      taken: 0,
      playing: true,
      draws: 0,
      pending: 1,
    })

    // 50 ms AT 60/s IS THREE STEPS.
    l.hist.length = 101
    c.run(250)
    expect({ taken: l.taken, playing: l.playing, draws }).toEqual({ taken: 3, playing: true, draws: 1 })
  })

  /**
   * **A LEG STILL RECORDING HOLDS AT ITS FRONTIER, PLAYING**, and steps on at its own speed when a frame comes, its
   * carry dropped there: at 15/s a 100 ms frame is worth 1.5 steps, so the half step kept through one held frame would
   * make the next frame's two.
   */
  it('holds at a frontier whose `done` is null, still playing, and steps on when a frame comes', () => {
    const c = clock()
    let draws = 0
    const p = createPlayer({ speed: () => 15, draw: () => draws++, frame: c.frame })
    const l = leg(0, 1, null)
    p.toggle(l)
    c.run(0)
    c.run(100)
    expect({ taken: l.taken, playing: l.playing, draws, pending: c.pending }).toEqual({
      taken: 0,
      playing: true,
      draws: 0,
      pending: 1,
    })

    l.frames = 5
    c.run(200)
    expect({ taken: l.taken, playing: l.playing, draws }).toEqual({ taken: 1, playing: true, draws: 1 })
  })

  /** The setup is steps 2 to 4 of the ring, and the play is given what one step of it is. */
  it('steps by what the press gave it, a setup being one step, and holds at one half recorded', () => {
    const c = clock()
    const p = createPlayer({ speed: () => 10, draw: () => undefined, frame: c.frame })
    const hist = new History<number>(1_000)
    for (const step of [0, 1, 2, 3]) hist.push(step, 1)
    const l = { playing: false, done: null, shown: true, hist }
    p.toggle(l, () => hist.forward((step) => step < 2 || step > 4))
    const steps: number[] = []
    const next = (t: number): void => {
      c.run(t)
      steps.push(hist.currentStep)
    }
    for (const t of [0, 100, 200, 300]) next(t)
    expect({ steps, playing: l.playing }).toEqual({ steps: [0, 1, 1, 1], playing: true })
    for (const step of [4, 5, 6]) hist.push(step, 1)
    for (const t of [400, 500, 600]) next(t)
    expect(steps.slice(4)).toEqual([5, 6, 6])
  })

  /**
   * **⏵ PLAYS ON PAST THE STEP CAP WHILE A VIEW SHOWS THE LEG** (hidden-recording spec §5.7, Q-a): it holds at a `capped`
   * frontier as at one still recording, its carry dropped, since its `head` makes the worker raise the cap.
   */
  it('holds at a `capped` frontier on a shown leg, and steps on when a frame comes', () => {
    const c = clock()
    let draws = 0
    const p = createPlayer({ speed: () => 15, draw: () => draws++, frame: c.frame })
    const l = leg(0, 1, 'capped')
    p.toggle(l)
    c.run(0)
    c.run(100)
    expect({ taken: l.taken, playing: l.playing, draws, pending: c.pending }).toEqual({
      taken: 0,
      playing: true,
      draws: 0,
      pending: 1,
    })

    l.frames = 5
    c.run(200)
    expect({ taken: l.taken, playing: l.playing, draws }).toEqual({ taken: 1, playing: true, draws: 1 })
  })

  /**
   * **A LEG NO VIEW SHOWS STOPS AT ITS CAP**, so that its view, shown again, has the stop and `continue` to offer; a
   * frontier still recording holds it, seen or not.
   */
  it('stops at a `capped` frontier no view shows, where one still recording holds', () => {
    const c = clock()
    let draws = 0
    const p = createPlayer({ speed: () => 60, draw: () => draws++, frame: c.frame })
    const capped = leg(0, 1, 'capped', false)
    const recording = leg(0, 1, null, false)
    p.toggle(capped)
    p.toggle(recording)
    c.run(0)
    c.run(100)
    expect({ capped: capped.playing, recording: recording.playing, draws }).toEqual({
      capped: false,
      recording: true,
      draws: 1,
    })
  })

  it.each(['ended', 'depth-refused', 'stack-full', 'heap-full', 'memory-full', 'memory-limit'] as const)(
    'stops at a frontier whose `done` is %s, on a shown leg',
    (done) => {
      const c = clock()
      const p = createPlayer({ speed: () => 60, draw: () => undefined, frame: c.frame })
      const l = leg(0, 1, done)
      p.toggle(l)
      c.run(0)
      c.run(100)
      expect({ playing: l.playing, pending: c.pending }).toEqual({ playing: false, pending: 0 })
    },
  )

  it('lets go of a leg whose flag something else cleared', () => {
    const c = clock()
    const p = createPlayer({ speed: () => 60, draw: () => undefined, frame: c.frame })
    const l = leg(100)
    p.toggle(l)
    c.run(0)
    l.playing = false
    c.run(100)
    expect(l.taken).toBe(0)
    expect(c.pending).toBe(0)
  })

  it('reads the speed on every frame', () => {
    const c = clock()
    let speed = 1
    const p = createPlayer({ speed: () => speed, draw: () => undefined, frame: c.frame })
    const l = leg(10_000)
    p.toggle(l)
    c.run(0)
    c.run(100)
    const slow = l.taken
    speed = 5000
    c.run(200)
    expect(l.taken - slow).toBe(500)
  })
})
