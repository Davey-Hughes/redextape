import { setFlagsFromString } from 'node:v8'
import { runInNewContext } from 'node:vm'
import { beforeEach, describe, expect, it } from 'vitest'
import { defaultTmKey } from '../../src/flag-keys'
import { History } from '../../src/history'
import { HISTORY_BYTES } from '../../src/protocol'
import { type RecordLeg, Streams } from '../../src/streams'
import type { TmState } from '../../src/types'

/**
 * A full collection, on demand: `--expose-gc` set at run time, and the `gc` it exposes read out of a new context, since
 * this one was made before the flag was.
 */
function collector(): () => void {
  setFlagsFromString('--expose-gc')
  return runInNewContext('gc') as () => void
}

/**
 * The `Array` methods that move or copy an array's elements, for `arrayWork`: `Symbol.iterator` is what a spread and a
 * `for…of` read an array through.
 */
const MOVERS: readonly PropertyKey[] = [
  'shift',
  'unshift',
  'splice',
  'slice',
  'copyWithin',
  'concat',
  'filter',
  'map',
  'flat',
  'toSpliced',
  'toSorted',
  'toReversed',
  'with',
  Symbol.iterator,
]

type Method = (...args: unknown[]) => unknown

/**
 * **THE WORK `run` DOES THROUGH THE ARRAY METHODS THAT MOVE OR COPY ELEMENTS, COUNTED IN ELEMENTS RATHER THAN TIMED**:
 * each of `MOVERS`, and `Array.from`, is wrapped while `run` runs, and every call is charged the whole length of the
 * array it reads, so `moved` is an upper bound on the elements those calls moved or copied and `longest` is the
 * longest array any of them met. A count holds on a runner of any speed, where a time would hold only on the machine it
 * was taken on.
 *
 * **ONLY WORK DONE THROUGH THESE METHODS IS COUNTED.** A copy written as a loop over the indices, or made by a method not
 * listed, is charged nothing.
 */
function arrayWork(run: () => void): { moved: number; longest: number } {
  const proto = Array.prototype as unknown as Record<PropertyKey, Method>
  const statics = Array as unknown as Record<'from', Method>
  const saved = new Map(MOVERS.map((key) => [key, proto[key] as Method] as const))
  const from = statics.from
  let moved = 0
  let longest = 0
  const charge = (length: number): void => {
    moved += length
    longest = Math.max(longest, length)
  }
  // `Map.prototype.forEach`, NOT `for (const [key, original] of saved)`: destructuring an entry reads it through the
  // array iterator, which is wrapped here too, so the restore would charge itself two elements an entry.
  saved.forEach((original, key) => {
    proto[key] = function (this: unknown[], ...args: unknown[]): unknown {
      charge(this.length)
      return original.apply(this, args)
    }
  })
  statics.from = function (this: unknown, ...args: unknown[]): unknown {
    charge((args[0] as { length?: number } | null | undefined)?.length ?? 0)
    return from.apply(this, args)
  }
  try {
    run()
  } finally {
    saved.forEach((original, key) => {
      proto[key] = original
    })
    statics.from = from
  }
  return { moved, longest }
}

describe('History', () => {
  let h: History<string>
  beforeEach(() => {
    h = new History<string>(1_000)
  })

  it('starts empty with no current frame', () => {
    expect(h.length).toBe(0)
    expect(h.current).toBeUndefined()
  })

  it('numbers the first frame step 0 — the state before any step', () => {
    h.push('a', 10)
    expect(h.oldestStep).toBe(0)
    expect(h.newestStep).toBe(0)
    h.push('b', 10)
    expect(h.newestStep).toBe(1)
  })

  it('opens on step 0 however many frames arrive', () => {
    h.push('a', 10)
    h.push('b', 10)
    h.push('c', 10)
    expect(h.current).toBe('a')
    expect(h.head).toBe(0)
    expect(h.currentStep).toBe(0)
  })

  it('does not follow from a step onto the newest frame', () => {
    h.push('a', 10)
    h.push('b', 10)
    expect(h.forward()).toBe(true)
    h.push('c', 10)
    expect(h.current).toBe('b')
    expect(h.currentStep).toBe(1)
  })

  it('a seek onto the newest frame does not follow', () => {
    h.push('a', 10)
    h.push('b', 10)
    h.seek(1)
    h.push('c', 10)
    expect(h.current).toBe('b')
  })

  it('follow(true) carries the head with every push, follow(false) leaves it where it is', () => {
    h.push('a', 10)
    h.push('b', 10)
    h.follow(true)
    expect(h.current, 'the head goes to the newest frame at once').toBe('b')
    h.push('c', 10)
    h.push('d', 10)
    expect(h.current).toBe('d')
    h.follow(false)
    h.push('e', 10)
    expect(h.current).toBe('d')
  })

  /** A ring with room for every frame a case pushes, so that no eviction moves the head. */
  const roomy = (frames: number): History<number> => {
    const ring = new History<number>(1_000_000)
    for (let step = 0; step < frames; step++) ring.push(step, 1)
    return ring
  }

  /** One chunk of the worker's recording, `RECORD_CHUNK` frames. */
  const chunk = (ring: History<number>): void => {
    const from = ring.newestStep + 1
    for (let step = from; step < from + 256; step++) ring.push(step, 1)
  }

  it('▶ at the frontier owes one step: a chunk of 256 frames moves the head one frame', () => {
    const ring = roomy(3)
    ring.seek(2)
    expect(ring.forward(), 'precondition: the head is at the frontier').toBe(false)
    ring.awaitStep()
    expect(ring.stepOwed).toBe(true)
    chunk(ring)
    expect({ step: ring.currentStep, owed: ring.stepOwed }).toEqual({ step: 3, owed: false })
    chunk(ring)
    expect(ring.currentStep, 'the next chunk leaves the head').toBe(3)
  })

  it('forward at the frontier does not follow', () => {
    h.push('a', 10)
    expect(h.forward()).toBe(false)
    h.push('b', 10)
    h.push('c', 10)
    expect(h.current).toBe('a')
    expect(h.stepOwed).toBe(false)
  })

  it('a head moved back after ▶ is not moved by the chunk, though stepped onto the newest frame again', () => {
    const ring = roomy(3)
    ring.seek(2)
    ring.awaitStep()
    expect(ring.back()).toBe(true)
    expect(ring.forward(), 'precondition: ▶ steps back onto the newest frame').toBe(true)
    chunk(ring)
    expect(ring.currentStep).toBe(2)
  })

  it('awaitStep with the head behind the newest frame: the push leaves the head where it is, and spends the step', () => {
    const ring = roomy(3)
    ring.seek(1)
    ring.awaitStep()
    chunk(ring)
    expect({ step: ring.currentStep, owed: ring.stepOwed }).toEqual({ step: 1, owed: false })
  })

  it('a step owed while following is carried with the rest: following wins', () => {
    const ring = roomy(3)
    ring.follow(true)
    ring.awaitStep()
    chunk(ring)
    expect(ring.currentStep).toBe(ring.newestStep)
  })

  it.each([
    ['◀', (ring: History<number>) => ring.back()],
    ['a seek', (ring: History<number>) => ring.seek(2)],
    ['↺', (ring: History<number>) => ring.toStart()],
    ['follow(false)', (ring: History<number>) => ring.follow(false)],
    ['follow(true)', (ring: History<number>) => ring.follow(true)],
  ])('%s drops an owed step', (_, op) => {
    const ring = roomy(3)
    ring.seek(2)
    ring.awaitStep()
    op(ring)
    expect(ring.stepOwed).toBe(false)
  })

  /** Steps 3 to 6 are a setup, whose first instruction, step 2, is a stop. */
  describe('over frames that are not stops', () => {
    const over = (step: number): boolean => step < 3 || step > 6
    const at = (ring: History<number>) => ({ step: ring.currentStep, owed: ring.stepOwed })
    /** `roomy(frames)` with its head on `step`. */
    const on = (step: number, frames: number): History<number> => {
      const ring = roomy(frames)
      ring.seek(step)
      return ring
    }

    it('▶ and ◀ go to the next stop and the one before', () => {
      const ring = on(1, 9)
      const steps: number[] = []
      while (ring.forward(over)) steps.push(ring.currentStep)
      expect(steps).toEqual([2, 7, 8])
      steps.length = 0
      while (ring.back(over)) steps.push(ring.currentStep)
      expect(steps).toEqual([7, 2, 1, 0])
    })

    it('from inside a setup, ▶ goes to its end and ◀ to its start', () => {
      const ring = on(4, 9)
      ring.forward(over)
      expect(ring.currentStep).toBe(7)
      ring.seek(4)
      ring.back(over)
      expect(ring.currentStep).toBe(2)
    })

    it('every frame is a stop where none is said', () => {
      const ring = on(3, 9)
      ring.forward()
      expect(ring.currentStep).toBe(4)
      ring.back()
      expect(ring.currentStep).toBe(3)
    })

    it('▶ with no stop recorded ahead moves nothing, so that the head never enters the setup', () => {
      const ring = on(2, 6)
      expect([ring.forward(over), ring.hasNext(over), ring.hasNext()]).toEqual([false, false, true])
      expect(ring.currentStep).toBe(2)
      ring.push(6, 1)
      expect(ring.hasNext(over)).toBe(false)
      ring.push(7, 1)
      expect(ring.hasNext(over)).toBe(true)
    })

    it('◀ stops at the oldest frame kept though it is inside a setup, and goes no further', () => {
      const ring = new History<number>(5)
      ring.follow(true)
      for (let step = 0; step < 10; step++) ring.push(step, 1)
      expect(ring.oldestStep, 'precondition: inside the setup').toBe(4)
      ring.seek(3)
      expect(ring.currentStep, 'precondition: the first stop after it').toBe(7)
      expect(ring.back(over)).toBe(true)
      expect(ring.currentStep).toBe(4)
      expect(ring.back(over)).toBe(false)
    })

    it('a step owed is kept, over pushes and chunks, until a stop comes', () => {
      const ring = on(2, 3)
      ring.awaitStep(over)
      for (const step of [3, 4]) ring.push(step, 1)
      expect(at(ring), 'after the first chunk').toEqual({ step: 2, owed: true })
      for (const step of [5, 6]) ring.push(step, 1)
      expect(at(ring), 'after the second').toEqual({ step: 2, owed: true })
      for (const step of [7, 8]) ring.push(step, 1)
      expect(at(ring), 'after the third').toEqual({ step: 7, owed: false })
    })

    it('is paid by a frame put in the newest one’s place, as a run that ends inside a setup does', () => {
      const ring = new History<{ step: number; next: number | null }>(1_000)
      const stops = ({ step, next }: { step: number; next: number | null }): boolean => over(step) || next === null
      for (let step = 0; step < 5; step++) ring.push({ step, next: step }, 1)
      ring.seek(2)
      ring.awaitStep(stops)
      ring.replaceNewest({ step: 4, next: 4 }, 1)
      expect([ring.currentStep, ring.stepOwed], 'one that is no stop').toEqual([2, true])
      ring.replaceNewest({ step: 4, next: null }, 1)
      expect([ring.currentStep, ring.stepOwed]).toEqual([4, false])
    })

    it('is not owed where a stop is recorded ahead already', () => {
      const ring = on(2, 9)
      ring.awaitStep(over)
      expect(ring.stepOwed).toBe(false)
    })

    it('is dropped by an ask whose own stop is recorded ahead already', () => {
      const ring = on(2, 5)
      ring.awaitStep(over)
      ring.awaitStep()
      expect(ring.stepOwed).toBe(false)
    })

    it('is not owed on an empty ring, whose first frame is the one the head opens on', () => {
      const ring = new History<number>(1_000)
      ring.awaitStep()
      expect(ring.stepOwed).toBe(false)
      ring.push(0, 1)
      ring.push(1, 1)
      expect(ring.currentStep).toBe(0)
    })

    it('goes by the last press: a step taken pays it, and one owed again by other stops takes its place', () => {
      const ring = on(2, 5)
      ring.awaitStep(over)
      expect(ring.forward(), 'pressed where every frame is a stop').toBe(true)
      expect(at(ring)).toEqual({ step: 3, owed: false })
      ring.seek(4)
      ring.awaitStep(over)
      ring.awaitStep()
      ring.push(5, 1)
      expect(at(ring)).toEqual({ step: 5, owed: false })
    })

    it('goes by what the stops are when a frame comes, to the first of them past the head', () => {
      let all = false
      const ring = on(2, 3)
      ring.awaitStep((step) => all || over(step))
      ring.push(3, 1)
      all = true
      ring.push(4, 1)
      expect(at(ring)).toEqual({ step: 3, owed: false })
    })

    it.each([
      ['◀', (ring: History<number>) => ring.back(over)],
      ['a seek', (ring: History<number>) => ring.seek(2)],
      ['↺', (ring: History<number>) => ring.toStart()],
      ['a recompile', (ring: History<number>) => ring.clear()],
      ['⏭ stopped', (ring: History<number>) => ring.follow(false)],
    ])('is dropped inside a setup by %s', (_, op) => {
      const ring = on(2, 5)
      ring.awaitStep(over)
      op(ring)
      expect(ring.stepOwed).toBe(false)
    })

    it('⏭ goes to the newest stop, and not back to one behind the head', () => {
      const ring = on(0, 6)
      ring.toNewest(over)
      expect(ring.currentStep).toBe(2)
      ring.seek(4)
      ring.toNewest(over)
      expect(ring.currentStep).toBe(4)
      ring.toNewest()
      expect(ring.currentStep).toBe(5)
    })
  })

  it('stays on step 0 after toStart, even on a ring of one frame, as frames arrive', () => {
    h.push('a', 10)
    h.toStart()
    h.push('b', 10)
    expect(h.current).toBe('a')
    h.seek(1)
    h.toStart()
    h.push('c', 10)
    expect(h.current).toBe('a')
    expect(h.head).toBe(0)
  })

  it('does not move the head off a scrubbed-back position when new frames arrive', () => {
    h.push('a', 10)
    h.push('b', 10)
    h.seek(1)
    h.back()
    expect(h.current).toBe('a')
    h.push('c', 10)
    expect(h.current).toBe('a')
    expect(h.head).toBe(0) // NOT the frontier (length is now 3) — the push must not have yanked it
  })

  it('clamps back at the oldest and forward at the frontier', () => {
    h.push('a', 10)
    h.push('b', 10)
    expect(h.back()).toBe(false)
    expect(h.forward()).toBe(true)
    expect(h.forward()).toBe(false)
  })

  // The ring caps BYTES, not frames. A λ frame's size depends on the program (`frame_cost_probe`
  // measures it), so a frame count would be a memory policy spanning three orders of magnitude.
  it('evicts oldest-first when the frames before the newest pass the byte budget', () => {
    // FOLLOWING, as a run's ring is: a head left on step 0 keeps the frame under it.
    h.follow(true)
    for (let i = 0; i < 5; i++) h.push(`f${i}`, 300)
    // Budget is 1,000; each frame costs 300, so the frames before the newest fit three to a ring (900 bytes), and a
    // 5th push puts four (1,200) before it — evict down to where they fit, oldest-first.
    expect(h.length).toBe(4)
    expect(h.evicted).toBe(true)
    expect(h.oldestStep).toBe(1)
    expect(h.newestStep).toBe(4)
    expect(h.current).toBe('f4')
  })

  /**
   * **A FIRST FILL PASSES ITS WINDOW BY UP TO ONE FRAME** (`streams.ts` checks its charge before each step), and the
   * window is the ring's budget, so the ring keeps that whole recording and the run still opens on step 0.
   */
  it('keeps a recording that passes its budget by its newest frame whole', () => {
    for (let i = 0; i < 4; i++) h.push(`f${i}`, 300)
    expect(h.length).toBe(4)
    expect(h.evicted).toBe(false)
    expect(h.current).toBe('f0')
  })

  /**
   * The same through the stream engine, for a leg given half a history: its first fill and its ring have one budget, so
   * step 0 is there to go back to. **THE RING FOLLOWS**, since a head left on step 0 would keep that frame whatever the
   * budget.
   */
  it('a run recorded to its budget still opens on step 0', async () => {
    const budget = HISTORY_BYTES / 2
    // The 1,001st frame passes the budget, by half of itself.
    const size = budget / 1_000.5
    const ring = new History<TmState>(HISTORY_BYTES)
    ring.clear(budget)
    ring.follow(true)
    let at = 0
    const frame = (): TmState => ({ step: at }) as unknown as TmState
    const leg: RecordLeg<'tm', object> = {
      key: defaultTmKey('unary', null),
      leg: 'tm',
      budget,
      handle: () => ({}),
      available: () => true,
      frame,
      bytes: () => size,
      step: () => {
        at += 1
        return true
      },
      end: () => 'ended',
      raise: () => undefined,
      rewind: () => undefined,
    }
    const streams = new Streams({
      epoch: () => 0,
      owns: () => true,
      post: ({ frames }) => {
        for (const f of frames as readonly TmState[]) ring.push(f, size)
      },
      yieldToEventLoop: () => Promise.resolve(),
      memory: () => 0,
      result: () => undefined,
      failed: () => undefined,
    })
    await streams.build(1, [leg], () => ring.push(frame(), size))

    ring.toStart()
    expect({ step: ring.currentStep, newest: ring.newestStep }).toEqual({ step: 0, newest: 1_000 })
    ring.follow(true)
    ring.push(frame(), size)
    expect(ring.oldestStep, 'one frame more than the fill').toBe(1)
  })

  it('keeps at least one frame however large it is', () => {
    h.follow(true)
    h.push('huge', 10_000)
    expect(h.length).toBe(1)
    expect(h.current).toBe('huge')
    h.push('next', 10)
    expect(h.length).toBe(1)
    expect(h.current).toBe('next')
  })

  /**
   * **THE FRAME UNDER THE HEAD IS NEVER EVICTED** (hidden-recording spec §6), so frames recorded before the worker
   * learned of a head moved back leave that head where it was put, past the budget: ↺'s seek to the oldest frame of a
   * ring a first fill left full.
   */
  it('keeps the frame under the head past the budget', () => {
    h.follow(true)
    for (let i = 0; i < 4; i++) h.push(`f${i}`, 300)
    h.toStart()
    h.push('f4', 300)
    h.push('f5', 300)
    expect({ step: h.currentStep, current: h.current, oldest: h.oldestStep, length: h.length }).toEqual({
      step: 0,
      current: 'f0',
      oldest: 0,
      length: 6,
    })
  })

  /**
   * **ONE RACE OF A HEAD SOUGHT BACK, UNDER ONE SLACK, IS NOT WALKED** (spec §5.3): the slack is the high mark the ring
   * is told, 250 here, and the largest frame. A ring full at 1,000 takes a race of three frames of 100 behind a head
   * on step 0, and ▶ off it drops nothing: ◀ can go back, and no earlier step is dropped.
   */
  it('after one race, ▶ off a parked step 0 keeps step 0 and ◀ can return to it', () => {
    const ring = new History<string>(1_000, 250)
    ring.follow(true)
    for (let i = 0; i < 11; i++) ring.push(`f${i}`, 100)
    ring.toStart()
    for (let i = 11; i < 14; i++) ring.push(`f${i}`, 100)
    expect(ring.forward()).toBe(true)
    expect({ step: ring.currentStep, oldest: ring.oldestStep, length: ring.length }).toEqual({
      step: 1,
      oldest: 0,
      length: 14,
    })
    expect(ring.back(), '◀ back to step 0').toBe(true)
  })

  /**
   * **A SECOND RACE IN A ROW IS WALKED BACK TO ONE SLACK PAST THE BUDGET**: 1,700 bytes after two races of three
   * frames, so a forward move evicts the frames behind the head while those before the newest pass 1,350, the budget
   * and a slack of 250 and a frame of 100, never the frame under the head. By ▶, a seek or following alike.
   */
  it('after two races in a row, a forward move evicts back to the budget and one slack, keeping the head’s frame', () => {
    const raced = () => {
      const ring = new History<string>(1_000, 250)
      ring.follow(true)
      for (let i = 0; i < 11; i++) ring.push(`f${i}`, 100)
      ring.toStart()
      for (let i = 11; i < 14; i++) ring.push(`f${i}`, 100)
      ring.seek(ring.length - 1)
      ring.toStart()
      for (let i = 14; i < 17; i++) ring.push(`f${i}`, 100)
      expect(ring.oldestStep, 'precondition: two races kept step 0').toBe(0)
      return ring
    }
    const stepped = raced()
    stepped.forward()
    expect({ step: stepped.currentStep, oldest: stepped.oldestStep }, 'one ▶').toEqual({ step: 1, oldest: 1 })
    expect(stepped.back(), '◀ at the oldest frame kept').toBe(false)
    for (let i = 0; i < 3; i++) stepped.forward()
    expect({ step: stepped.currentStep, oldest: stepped.oldestStep, length: stepped.length }, 'four ▶').toEqual({
      step: 4,
      oldest: 3,
      length: 14,
    })
    for (const [how, move, step] of [
      ['a seek', (r: History<string>) => r.seek(5), 5],
      ['following', (r: History<string>) => r.follow(true), 16],
    ] as const) {
      const ring = raced()
      move(ring)
      expect({ step: ring.currentStep, current: ring.current, oldest: ring.oldestStep }, how).toEqual({
        step,
        current: `f${step}`,
        oldest: 3,
      })
    }
  })

  it('keeps the head on the same frame when an older one is evicted', () => {
    // Head parked at 2 (not the frontier, and not 1) so a single eviction's correct decrement — to
    // 1 — is distinguishable from a mutant that merely zeroes the head or leaves it untouched.
    for (let i = 0; i < 5; i++) h.push(`f${i}`, 210)
    h.seek(2)
    const kept = h.current
    h.push('f5', 210) // evicts only f0; every surviving index drops by exactly one
    expect(h.oldestStep).toBe(1)
    expect(h.current).toBe(kept)
    expect(h.head).toBe(1)
    expect(h.currentStep).toBe(2) // firstStep 1, head 1 — the frame kept its own step number
  })

  it('gives the frame a step before the head, and none at the oldest frame it keeps, evicted or not', () => {
    expect(h.previous).toBeUndefined()
    for (let i = 0; i < 5; i++) h.push(`f${i}`, 210)
    expect(h.previous, 'none at step 0').toBeUndefined()
    h.seek(3)
    expect(h.previous).toBe('f2')
    h.push('f5', 210) // evicts f0, so the ring keeps steps 1 to 5
    expect(h.current).toBe('f3')
    expect(h.previous).toBe('f2')
    h.seek(0)
    expect(h.current).toBe('f1')
    expect(h.previous, 'none before the oldest frame kept, though step 0 was recorded').toBeUndefined()
  })

  it('gives the newest frame kept, wherever the head is, and none in an empty ring', () => {
    expect(h.newest, 'none in an empty ring').toBeUndefined()
    for (let i = 0; i < 5; i++) h.push(`f${i}`, 210)
    expect({ current: h.current, newest: h.newest }, 'the head behind it, on step 0').toEqual({
      current: 'f0',
      newest: 'f4',
    })
    h.seek(3)
    h.push('f5', 210) // evicts f0, so the ring keeps steps 1 to 5
    expect({ oldest: h.oldestStep, current: h.current, newest: h.newest }, 'after an eviction').toEqual({
      oldest: 1,
      current: 'f3',
      newest: 'f5',
    })
  })

  it('keeps a parked head on its frame when one push evicts most of the ring', () => {
    // A HUNDRED FRAMES OF 10 FILL THE 1,000, ONE OF 900 PASSES IT AS THE NEWEST, AND ONE MORE OF 10 THEN EVICTS STEPS 0
    // TO 89 IN ONE PUSH: ninety evicted places against twelve frames kept, so the ring cuts its evicted places off
    // inside this one push, with the head parked on step 95 across the cut.
    for (let step = 0; step < 100; step++) h.push(`f${step}`, 10)
    h.push('f100', 900)
    expect(h.oldestStep, 'precondition: nothing evicted before the last push').toBe(0)
    h.seek(95)
    h.push('f101', 10)
    expect(h.oldestStep).toBe(90)
    expect(h.length).toBe(12)
    expect(h.current).toBe('f95')
    expect(h.currentStep).toBe(95)
    expect(h.head).toBe(5)
    h.seek(0)
    expect(h.current).toBe('f90')
    h.seek(99)
    expect(h.current).toBe('f101')
  })

  it('keeps exactly the newest frames that fit, each at its own step, push after push', () => {
    // SIZES THAT EVICT NO FRAME, ONE OR MANY IN A PUSH, AND ONE FRAME OVER THE WHOLE BUDGET, after a run of small frames
    // that fills the ring with hundreds: the ring cuts its evicted places off at many different lengths. Each frame is
    // its own step number, so every frame kept says where it is. THE HEAD FOLLOWS, as a run's does, and each push reads
    // the oldest frame kept by a seek there.
    const ring = new History<number>(1_000)
    ring.follow(true)
    const sizes = [...Array.from({ length: 600 }, () => 1), 7, 300, 2, 50, 999, 3, 1_200, 40, 5]
    const size = (step: number) => sizes[step % sizes.length] ?? 0
    for (let step = 0; step < 5_000; step++) {
      ring.push(step, size(step))
      // THE OLDEST KEPT, WORKED OUT FROM THE SIZES ALONE: the furthest back the frames before the newest still fit the
      // budget, and the newest itself whatever it costs.
      let oldest = step
      let bytes = 0
      while (oldest > 0 && bytes + size(oldest - 1) <= 1_000) {
        oldest -= 1
        bytes += size(oldest)
      }
      expect(ring.oldestStep).toBe(oldest)
      expect(ring.newestStep).toBe(step)
      ring.seek(0)
      expect(ring.current).toBe(oldest)
      ring.follow(true)
    }
    for (let i = 0; i < ring.length; i++) {
      ring.seek(i)
      expect(ring.current).toBe(ring.currentStep)
    }
  })

  /**
   * **NO EVICTION MOVES OR COPIES THE FRAMES THE RING KEEPS THROUGH AN `Array` METHOD, HOWEVER MANY IT KEEPS**, but the
   * one cut that follows each run of as many evictions as frames kept. A `shift` of both arrays at every eviction
   * would, on a ring as large as a TM leg's first fill, move every frame kept (`History`'s doc). TWO SYNTHETIC RINGS:
   * 1,000 frames, and 69,008 to exercise a TM-sized history. What `arrayWork` charges is
   * what goes through its methods, and only that (its doc).
   *
   * **FOUR ELEMENTS PER EVICTION, AND THE BOUND HAS NO SLACK**: each cut slices the frames and their sizes out of arrays
   * holding as many evicted places again as frames kept, so it is charged four times the frames kept, once per that
   * many evictions: 8,000 for 2,000 evictions at 1,000 kept. Shifting is charged twice the frames kept per eviction.
   */
  it('evicts without moving the frames it keeps, however many it keeps', () => {
    for (const kept of [1_000, 69_008]) {
      // ONE BYTE A FRAME, AND THE FRAMES BEFORE THE NEWEST FIT THE BUDGET, so a budget of `kept - 1` keeps `kept`.
      const ring = new History<number>(kept - 1)
      ring.follow(true)
      for (let step = 0; step < kept; step++) ring.push(step, 1)
      const evicting = 2 * kept
      const { moved, longest } = arrayWork(() => {
        for (let step = kept; step < kept + evicting; step++) ring.push(step, 1)
      })
      expect(ring.oldestStep, 'precondition: every push evicted one frame').toBe(evicting)
      expect(ring.length, 'precondition: the ring kept its size').toBe(kept)
      expect(moved, `elements moved evicting ${evicting} frames from ${kept} kept`).toBeLessThanOrEqual(4 * evicting)
      expect(moved, 'the evicted places are cut off').toBeGreaterThan(0)
      expect(longest, 'the arrays never hold more than twice the frames kept').toBeLessThanOrEqual(2 * kept)
    }
  })

  /**
   * **AN EVICTED FRAME IS LET GO AT ONCE, NOT AT THE CUT.** The ring cuts its evicted places off only once they number
   * the frames it keeps, so a place that still held its frame until then would keep up to one ring's worth of evicted
   * frames alive beside the ring: on a TM leg, as many frames again as its history holds. Two frames are evicted here,
   * against ten kept, so no cut has run when the heap is collected.
   *
   * **A `WeakRef` IS HELD ALIVE UNTIL THE TASK THAT MADE IT ENDS**, so the collection waits a task first. The frame still
   * kept is the case's own control: a collection that saw it go would mean the ring kept nothing at all.
   */
  it('lets go of each frame it evicts at once, before cutting its place off', async () => {
    const gc = collector()
    // A HUNDRED BYTES A FRAME, AND THE NINE BEFORE THE NEWEST FIT THE 900, so the ring keeps ten.
    const ring = new History<object>(900)
    ring.follow(true)
    const refs: WeakRef<object>[] = []
    for (let step = 0; step < 10; step++) {
      const frame = { step }
      refs.push(new WeakRef(frame))
      ring.push(frame, 100)
    }
    ring.push({ step: 10 }, 100)
    ring.push({ step: 11 }, 100)
    expect(ring.oldestStep, 'precondition: two frames evicted').toBe(2)
    expect(ring.length, 'precondition: ten kept').toBe(10)
    await new Promise((resolve) => setTimeout(resolve, 0))
    gc()
    expect(
      refs.map((r) => r.deref() !== undefined),
      'the evicted frames are collected and the kept ones are not',
    ).toEqual([false, false, true, true, true, true, true, true, true, true])
    // THE RING IS READ AFTER THE COLLECTION, so it is alive through it by this case's own code and not by whatever the
    // engine happens to keep of a local nothing reads again.
    ring.seek(0)
    expect(ring.current).toEqual({ step: 2 })
    expect(ring.length).toBe(10)
  })

  it('seek clamps rather than throwing', () => {
    h.push('a', 10)
    h.push('b', 10)
    h.seek(-5)
    expect(h.current).toBe('a')
    expect(h.currentStep).toBe(0)
    h.seek(99)
    expect(h.current).toBe('b')
    expect(h.currentStep).toBe(1)
  })

  it('clear resets everything including the step numbering', () => {
    h.push('a', 10)
    h.push('b', 900)
    h.clear()
    expect(h.length).toBe(0)
    expect(h.evicted).toBe(false)
    expect(h.head).toBe(0)
    // Prove #bytes actually reset to 0, not just #frames/#sizes: if the earlier 900-byte frame's
    // cost lingered, these two 200-byte pushes would together exceed the 1,000 budget and evict the
    // first of them, dropping length to 1 with oldestStep 1 instead of length 2 / oldestStep 0.
    h.push('x', 200)
    h.push('y', 200)
    expect(h.length).toBe(2)
    expect(h.oldestStep).toBe(0)
  })

  /**
   * **THE SLACK A FORWARD MOVE KEEPS IS THE NEW BUDGET'S TOO**: a quarter of 1,000 and a frame of 100 past it, so once
   * a head sought back moves on, three frames that came meanwhile cost step 0 nothing, and four drop it.
   */
  it('clear takes a new budget', () => {
    const ring = new History<string>(2_000, 500)
    const push = (count: number): void => {
      for (let i = 0; i < count; i++) ring.push('f', 100)
    }
    /** The oldest step kept once the head, sought back from a full ring, moves on after `late` frames more. */
    const raced = (late: number): number => {
      ring.follow(true)
      push(11)
      ring.toStart()
      push(late)
      ring.forward()
      return ring.oldestStep
    }
    ring.clear(1_000)
    ring.follow(true)
    push(12)
    expect({ oldest: ring.oldestStep, length: ring.length }, 'followed').toEqual({ oldest: 1, length: 11 })
    ring.clear()
    expect(raced(3), 'emptied again, to the same budget').toBe(0)
    ring.clear()
    expect(raced(4)).toBe(1)

    ring.clear(50)
    ring.follow(true)
    push(2)
    expect({ step: ring.currentStep, length: ring.length }, 'frames larger than the budget').toEqual({
      step: 1,
      length: 1,
    })
  })

  it('clear forgets an eviction the ring has not yet cut off', () => {
    // FOUR FRAMES OF 400 IN 1,000 EVICT THE FIRST, and one evicted place against three kept is no cut, so the evicted
    // place is still in the arrays when `clear` runs.
    h.follow(true)
    h.push('a', 400)
    h.push('b', 400)
    h.push('c', 400)
    h.push('d', 400)
    expect(h.oldestStep, 'precondition: one frame evicted').toBe(1)
    expect(h.length, 'precondition: three kept').toBe(3)
    h.clear()
    expect(h.length).toBe(0)
    expect(h.oldestStep).toBe(0)
    expect(h.current).toBeUndefined()
    h.push('x', 200)
    h.push('y', 200)
    expect(h.length).toBe(2)
    expect(h.newestStep).toBe(1)
    expect(h.current).toBe('x')
    h.seek(1)
    expect(h.current).toBe('y')
  })

  /**
   * **AN END'S OWN FRAME TAKES THE NEWEST FRAME'S PLACE AND IS NO STEP** (`FramesReply`'s `endFrame`): the steps, the
   * length and a head behind it are as they were, and a head on the newest frame now shows it.
   */
  it('puts a frame in the newest frame’s place, at its step, leaving a head behind it where it was', () => {
    h.push('a', 10)
    h.push('b', 10)
    h.push('c', 10)
    h.replaceNewest('C', 10)
    expect({ length: h.length, newest: h.newestStep, head: h.head, current: h.current }).toEqual({
      length: 3,
      newest: 2,
      head: 0,
      current: 'a',
    })
    h.seek(2)
    expect({ current: h.current, previous: h.previous, step: h.currentStep }).toEqual({
      current: 'C',
      previous: 'b',
      step: 2,
    })
  })

  it('shows the frame put in the newest’s place to a head following there, which follows on from it', () => {
    h.follow(true)
    h.push('a', 10)
    h.push('b', 10)
    h.replaceNewest('B', 10)
    expect({ head: h.head, current: h.current }).toEqual({ head: 1, current: 'B' })
    h.push('c', 10)
    expect(h.current).toBe('c')
  })

  it('keeps a step owed, which the next push still pays', () => {
    h.push('a', 10)
    h.push('b', 10)
    h.seek(1)
    h.awaitStep()
    h.replaceNewest('B', 10)
    expect({ owed: h.stepOwed, current: h.current }).toEqual({ owed: true, current: 'B' })
    h.push('c', 10)
    expect({ owed: h.stepOwed, current: h.current }).toEqual({ owed: false, current: 'c' })
  })

  /**
   * The ring's bytes count the frame put in, not the one it replaced: four frames of 300 with the newest replaced by
   * one of 10 hold 910 bytes before a fifth push, within the budget of 1,000, so that push evicts nothing, where the
   * replaced frame's 300 would have made 1,200 and evicted the oldest.
   */
  it('charges the frame put in, not the one it replaced', () => {
    h.follow(true)
    for (let i = 0; i < 4; i++) h.push(`f${i}`, 300)
    h.replaceNewest('end', 10)
    h.push('g', 300)
    expect({ length: h.length, oldest: h.oldestStep, evicted: h.evicted }).toEqual({
      length: 5,
      oldest: 0,
      evicted: false,
    })
  })

  /**
   * **THE FRAME PUT IN COUNTS TOWARD THE LARGEST FRAME, AS A PUSHED ONE DOES**, so a forward move keeps the slack of
   * every frame the ring has held (`#movedOn`). Fourteen frames of 100 behind a head at step 0, the newest replaced by
   * one of 500, are 1,300 bytes before the newest: within the budget of 1,000 and a slack of 500, so a seek to the end
   * evicts nothing, where a slack of the largest pushed frame, 100, would evict the two oldest.
   */
  it('counts the frame put in toward the largest frame, which a forward move’s slack keeps', () => {
    for (let i = 0; i < 14; i++) h.push(`f${i}`, 100)
    h.replaceNewest('end', 500)
    h.seek(13)
    expect({ length: h.length, oldest: h.oldestStep, evicted: h.evicted, current: h.current }).toEqual({
      length: 14,
      oldest: 0,
      evicted: false,
      current: 'end',
    })
  })

  /**
   * **AN EMPTY RING TAKES NEITHER THE FRAME NOR ITS BYTES**: after a frame of the whole budget offered to it, eleven
   * frames of 100 followed by the head are 1,000 bytes before the newest, within the budget of 1,000, so the pushes
   * evict nothing, where the frame's bytes counted would evict from the second push on.
   */
  it('takes no frame into an empty ring, and none of its bytes', () => {
    h.replaceNewest('x', 1_000)
    expect({ length: h.length, current: h.current }).toEqual({ length: 0, current: undefined })
    h.follow(true)
    for (let i = 0; i < 11; i++) h.push(`f${i}`, 100)
    expect({
      length: h.length,
      oldest: h.oldestStep,
      newest: h.newestStep,
      evicted: h.evicted,
      current: h.current,
    }).toEqual({
      length: 11,
      oldest: 0,
      newest: 10,
      evicted: false,
      current: 'f10',
    })
  })

  it('clear forgets that the head was following', () => {
    h.push('a', 10)
    h.push('b', 10)
    h.follow(true)
    h.clear()
    h.push('x', 10)
    h.push('y', 10)
    expect(h.current).toBe('x')
  })
})
