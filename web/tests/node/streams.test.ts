import { describe, expect, it } from 'vitest'
import { History } from '../../src/history'
import { LEGS } from '../../src/legs'
import {
  type FirstFrames,
  type FramesReply,
  HISTORY_BYTES,
  LAMBDA_MEMORY_LIMIT,
  type Leg,
  type LegFrame,
  LOOKAHEAD_HIGH,
  LOOKAHEAD_LOW,
  RECORD_CHUNK,
  type RecordEnd,
  type RunReply,
} from '../../src/protocol'
import { type HeadAt, type RecordLeg, type StreamHost, Streams } from '../../src/streams'

/**
 * The stream engine's contract, against fake legs and a fake host. A fake leg's cursor is a step count and each frame
 * the step it stands on, all charged `FRAME`, so a run of frames that skips a step shows as a gap. The host keeps every
 * post, `result` and failure in the order they come, and each yield waits until the case lets it go.
 */

/** A window of 4,096 frames, sixteen chunks, so the high mark is four chunks and the low mark two. */
const FRAME = HISTORY_BYTES / 4096
const WINDOW = HISTORY_BYTES / FRAME
const HIGH = LOOKAHEAD_HIGH / FRAME
const LOW = LOOKAHEAD_LOW / FRAME
const GEN = 1
const MIB = 1024 * 1024

/**
 * A cursor: where it stands, its length, the cap a step stops at and how far a raise moves it, a step that throws, and
 * what each of its frames is charged.
 */
type Cursor = {
  at: number
  readonly length: number
  cap: number
  readonly raise: number
  readonly finish: RecordEnd
  raises: number
  readonly throwAt: number | null
  readonly size: number
  /**
   * Whether the run ends as a clif trap does: the step that fails at its end counts none and moves nothing, but the
   * cursor's frame says from then on that nothing runs next, and the leg reads that frame at its end (`endFrame`).
   */
  readonly faults: boolean
  /** Set by the step that fails at the run's end, as a cursor's status is. */
  over: boolean
}

const cursor = (length: number, over: Partial<Cursor> = {}): Cursor => ({
  at: 0,
  length,
  cap: Number.POSITIVE_INFINITY,
  raise: 5_000,
  finish: 'ended',
  raises: 0,
  throwAt: null,
  size: FRAME,
  faults: false,
  over: false,
  ...over,
})

/** Every step from `from` to `to`, both included. */
const range = (from: number, to: number): number[] => Array.from({ length: to - from + 1 }, (_, i) => from + i)

/** One macrotask, by which every microtask queued before it has run. */
const tick = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0))

function harness(cursors: Partial<Record<Leg, Cursor>>) {
  const live = { gen: GEN }
  const events: string[] = []
  const posts: FramesReply[] = []
  const results: number[] = []
  const failures: [Leg, number, unknown][] = []
  /** Each `forget` of the λ leg: the step it forgets below, and how many posts had gone before it. */
  const forgets: { step: number; posted: number }[] = []
  const yields: (() => void)[] = []
  const memory = { bytes: 64 * MIB }
  const epoch: Record<Leg, number> = { lambda: 0, rxm: 0, tm: 0, clif: 0, asm: 0 }
  const host: StreamHost = {
    epoch,
    owns: (gen) => gen === live.gen,
    post: (reply: RunReply) => {
      if (reply.kind !== 'frames') throw new Error(`the engine posted a ${reply.kind}`)
      posts.push(reply)
      const steps = (reply.frames as readonly { step: number }[]).map((f) => f.step)
      const span = steps.length === 0 ? '-' : `${steps[0]}..${steps.at(-1)}`
      events.push(`${reply.leg}@${reply.epoch} ${span} ${reply.done}`)
    },
    yieldToEventLoop: () => new Promise<void>((resolve) => yields.push(resolve)),
    memory: () => memory.bytes,
    result: (gen) => {
      results.push(gen)
      events.push(`result ${gen}`)
    },
    failed: (leg, gen, thrown) => {
      failures.push([leg, gen, thrown])
      events.push(`failed ${leg}`)
    },
  }
  const streams = new Streams(host)

  /** Leg `leg` over its cursor, which a leg given no cursor has but did not compile. */
  const legOf = <K extends Leg>(leg: K): RecordLeg<K, Cursor> => {
    const c = cursors[leg] ?? cursor(0)
    return {
      leg,
      handle: (gen) => (gen === live.gen ? c : null),
      available: () => cursors[leg] !== undefined,
      frame: (x) => ({ step: x.at, next: x.over ? null : x.at }) as unknown as LegFrame[K],
      bytes: () => c.size,
      step: (x) => {
        if (x.at === x.throwAt) throw new Error(`${leg} threw at step ${x.at}`)
        if (x.at >= x.length) x.over = true
        if (x.at >= Math.min(x.length, x.cap)) return false
        x.at += 1
        return true
      },
      end: (x) => (x.at < x.length ? 'capped' : x.finish),
      raise: (x) => {
        x.cap += x.raise
        x.raises += 1
      },
      rewind: (x) => {
        events.push(`rewind ${leg} from ${x.at}`)
        x.at = 0
        x.over = false
      },
      ...(c.faults
        ? { endFrame: (x: Cursor) => ({ step: x.at, next: x.over ? null : x.at }) as unknown as LegFrame[K] }
        : {}),
      ...(leg === 'lambda'
        ? { forget: (_: Cursor, step: number) => forgets.push({ step, posted: posts.length }) }
        : {}),
    }
  }

  const at = (first: FirstFrames, leg: Leg) => {
    const frame = first[leg] as { step: number } | null
    return frame === null ? '-' : String(frame.step)
  }

  return {
    live,
    events,
    posts,
    results,
    failures,
    forgets,
    memory,
    epoch,
    streams,
    legOf,
    build: () =>
      streams.build(GEN, { lambda: legOf('lambda'), rxm: legOf('rxm'), tm: legOf('tm') }, (first) =>
        events.push(`compiled ${LEGS.map((leg) => `${leg} ${at(first, leg)}`).join(', ')}`),
      ),
    head: (leg: Leg, step: number, over: Partial<HeadAt> = {}, epoch = 0) =>
      streams.head(GEN, leg, epoch, { step, playing: false, shown: true, oldest: 0, ...over }),
    /** Every step leg `leg`'s posts carried, in order, of `epoch` alone when given. */
    steps: (leg: Leg, epoch?: number): number[] =>
      posts
        .filter((p) => p.leg === leg && (epoch === undefined || p.epoch === epoch))
        .flatMap((p) => (p.frames as readonly { step: number }[]).map((f) => f.step)),
    /**
     * Leg `leg`'s lookahead in frames from a head on `step`, read off every post it made, where the engine's books drop
     * the replies more than a window behind the newest: the two agree only for a head within a window of the newest.
     */
    lookahead: (leg: Leg, step: number): number => {
      const lasts = posts
        .filter((p) => p.leg === leg && p.frames.length > 0)
        .map((p) => (p.frames as readonly { step: number }[]).at(-1)?.step ?? Number.NaN)
      return (lasts.at(-1) ?? Number.NaN) - (lasts.find((s) => s >= step) ?? Number.NaN)
    },
    dones: (leg: Leg): (RecordEnd | null)[] => posts.filter((p) => p.leg === leg).map((p) => p.done),
    /** Each post's end frame, as `[step, next]`, or `null` for a post with none. */
    endFrames: (leg: Leg): ([number, number | null] | null)[] =>
      posts
        .filter((p) => p.leg === leg)
        .map((p) => {
          const f = p.endFrame as { step: number; next: number | null } | undefined
          return f === undefined ? null : [f.step, f.next]
        }),
    /**
     * Leg `leg`'s frames as the page's ring holds them, as `[step, next]`: the step-0 frame `compiled` carries, then
     * each post's frames pushed and its end frame put in the newest's place, as the `frames` arm does.
     */
    ring: (leg: Leg): [number, number | null][] => {
      const hist = new History<{ step: number; next: number | null }>(Number.POSITIVE_INFINITY)
      hist.push({ step: 0, next: 0 }, FRAME)
      for (const p of posts.filter((p) => p.leg === leg)) {
        for (const f of p.frames as readonly { step: number; next: number | null }[]) hist.push(f, FRAME)
        const end = p.endFrame as { step: number; next: number | null } | undefined
        if (end !== undefined) hist.replaceNewest(end, FRAME)
      }
      return Array.from({ length: hist.length }, (_, i) => {
        hist.seek(i)
        const f = hist.current
        return [f?.step ?? Number.NaN, f?.next ?? null]
      })
    },
    /** Let the oldest waiting yield go, and every microtask it queues run. */
    release: async (times = 1) => {
      for (let n = 0; n < times; n += 1) {
        yields.shift()?.()
        await tick()
      }
    },
    /** Let yields go until the engine waits on none, failing a case whose engine records on and on. */
    drain: async (limit = 2_000) => {
      await tick()
      for (let n = 0; yields.length > 0; n += 1) {
        if (n === limit) throw new Error(`the engine was still recording after ${limit} chunks`)
        yields.shift()?.()
        await tick()
      }
    },
    waiting: () => yields.length,
    /**
     * Let yields go as `drain` does, and while `leg` runs, a head on its newest step before each, as the page reports
     * its head after every frames reply of a run (spec §5.7).
     */
    pace: async (leg: Leg, over: Partial<HeadAt> = {}, limit = 2_000) => {
      await tick()
      for (let n = 0; ; n += 1) {
        const newest = posts
          .filter((p) => p.leg === leg)
          .flatMap((p) => (p.frames as readonly { step: number }[]).map((f) => f.step))
          .at(-1)
        if (newest !== undefined && streams.mode(leg) === 'run')
          streams.head(GEN, leg, 0, { step: newest, playing: false, shown: true, oldest: 0, ...over })
        if (yields.length === 0) return
        if (n === limit) throw new Error(`the engine was still recording after ${limit} chunks`)
        yields.shift()?.()
        await tick()
      }
    },
  }
}

/** Whether `promise` has settled by the next macrotask. */
async function settled(promise: Promise<unknown>): Promise<boolean> {
  let done = false
  void promise.then(() => {
    done = true
  })
  await tick()
  return done
}

/** A harness whose build has recorded every first fill. */
async function filled(cursors: Partial<Record<Leg, Cursor>>) {
  const h = harness(cursors)
  const built = h.build()
  await h.drain()
  expect(await settled(built)).toBe(true)
  return h
}

describe('Streams, the first fills', () => {
  it('the first fill records one window from step 0 whatever the head says', async () => {
    const h = harness({ tm: cursor(10 * WINDOW) })
    const built = h.build()
    // A head that would hold a leg in `follow` at the high mark, `HIGH` frames on.
    h.head('tm', 0)
    expect(h.streams.filling().tm).toBe(true)
    await h.drain()
    expect(await settled(built)).toBe(true)
    expect(h.events[0]).toBe('compiled lambda -, rxm -, tm 0, clif -, asm -')
    expect(h.steps('tm')).toEqual(range(1, WINDOW - 1))
    expect(h.streams.filling().tm).toBe(false)
    expect(h.streams.mode('tm')).toBe('follow')
    expect(h.results).toEqual([GEN])
  })

  it('no head, no refill', async () => {
    const h = await filled({ tm: cursor(10 * WINDOW) })
    expect(h.steps('tm').at(-1)).toBe(WINDOW - 1)
    expect(h.waiting()).toBe(0)
  })

  it('announces none for a leg that did not compile and records none of it, and a leg over at step 0 posts its end alone', async () => {
    const h = await filled({ lambda: cursor(0), tm: cursor(1) })
    expect(h.events).toEqual([
      'compiled lambda 0, rxm -, tm 0, clif -, asm -',
      'lambda@0 - ended',
      'tm@0 1..1 ended',
      `result ${GEN}`,
    ])
    // A leg that did not compile takes no request: a rewind holds and raises nothing, and a run records nothing.
    let held = false
    await h.streams.rewind(GEN, 'rxm', 1, () => {
      held = true
    })
    h.streams.run(GEN, 'rxm', 0, null)
    h.streams.continue(GEN, 'rxm', 0)
    await h.drain()
    expect(held).toBe(false)
    expect(h.epoch.rxm).toBe(0)
    expect(h.posts.filter((p) => p.leg === 'rxm')).toEqual([])
  })

  it("a cap inside the first fill ends it: `follow`, `done: 'capped'`, and the build's `result`", async () => {
    const tm = cursor(10 * WINDOW, { cap: 1_000 })
    const h = await filled({ tm })
    expect(h.steps('tm')).toEqual(range(1, 1_000))
    expect(h.dones('tm').at(-1)).toBe('capped')
    expect(h.streams.filling().tm).toBe(false)
    expect(h.streams.mode('tm')).toBe('follow')
    expect(h.events.at(-1)).toBe(`result ${GEN}`)
    expect(h.results).toEqual([GEN])
    expect(tm.raises).toBe(0)
    expect(h.waiting()).toBe(0)
  })

  it('a playing, shown leg inside its first fill meets the cap and records on', async () => {
    const tm = cursor(10 * WINDOW, { cap: 1_000 })
    const h = harness({ tm })
    const built = h.build()
    h.head('tm', 0, { playing: true })
    await h.drain()
    expect(await settled(built)).toBe(true)
    expect(tm.raises).toBe(1)
    expect(h.steps('tm')).toEqual(range(1, WINDOW - 1))
    expect(h.dones('tm').every((d) => d === null)).toBe(true)
    expect(h.streams.filling().tm).toBe(false)
    expect(h.streams.mode('tm')).toBe('play-past-cap')
  })

  it.each<RecordEnd>(['ended', 'depth-refused', 'stack-full', 'heap-full', 'memory-full'])(
    "a leg's own end `%s` is posted as it is, and nothing records it further",
    async (end) => {
      const tm = cursor(100, { finish: end })
      const h = await filled({ tm })
      expect(h.dones('tm')).toEqual([end])
      expect(h.streams.mode('tm')).toBe('ended')
      h.streams.continue(GEN, 'tm', 0)
      h.streams.run(GEN, 'tm', 0, null)
      h.head('tm', 100, { playing: true })
      await h.drain()
      expect(tm.raises).toBe(0)
      expect(h.steps('tm')).toEqual(range(1, 100))
      expect(h.results).toEqual([GEN])
    },
  )

  it('a `run` taken during the first fill steps each step once', async () => {
    const h = harness({ tm: cursor(2 * WINDOW) })
    const built = h.build()
    h.streams.run(GEN, 'tm', 0, null)
    await h.pace('tm')
    expect(await settled(built)).toBe(true)
    expect(h.steps('tm')).toEqual(range(1, 2 * WINDOW))
    expect(h.dones('tm').at(-1)).toBe('ended')
  })

  it('a chunk that throws stops its leg, tells the host, and the other legs record on', async () => {
    const h = harness({ lambda: cursor(10 * WINDOW, { throwAt: 300 }), rxm: cursor(100), tm: cursor(10 * WINDOW) })
    const built = h.build()
    await h.drain()
    expect(await settled(built)).toBe(true)
    expect(h.failures.map(([leg, gen, thrown]) => [leg, gen, String(thrown)])).toEqual([
      ['lambda', GEN, 'Error: lambda threw at step 300'],
    ])
    // The chunk that threw posted nothing.
    expect(h.steps('lambda')).toEqual(range(1, RECORD_CHUNK))
    expect(h.streams.mode('lambda')).toBe('ended')
    expect(h.streams.filling().lambda).toBe(false)
    expect(h.steps('rxm')).toEqual(range(1, 100))
    expect(h.steps('tm')).toEqual(range(1, WINDOW - 1))
    expect(h.results, 'the fill a leg threw in owes no result').toEqual([])
  })

  it('a `fresh` fill whose chunk throws settles and owes no `result`', async () => {
    const h = await filled({ tm: cursor(100), clif: cursor(10 * WINDOW, { throwAt: 300 }) })
    const fresh = h.streams.fresh(GEN, h.legOf('clif'), 0)
    await h.drain()
    expect(await settled(fresh)).toBe(true)
    expect(h.failures.map(([leg]) => leg)).toEqual(['clif'])
    expect(h.steps('clif')).toEqual(range(0, RECORD_CHUNK))
    expect(h.results).toEqual([GEN])
  })
})

describe('Streams, follow', () => {
  it('`follow` pauses at the high mark and resumes only once a head brings the lookahead under the low mark', async () => {
    const h = await filled({ tm: cursor(10 * WINDOW) })
    // Step 3,500 stands in the reply that ends at step 3,584, one frame short of `LOW` behind the frontier.
    h.head('tm', 3_500)
    await h.drain()
    expect(h.steps('tm').at(-1)).toBe(3_584 + HIGH)
    // From a head on step 3,700 the lookahead is between the marks, and the leg stays paused.
    expect(h.lookahead('tm', 3_700)).toBeGreaterThanOrEqual(LOW)
    expect(h.lookahead('tm', 3_700)).toBeLessThan(HIGH)
    h.head('tm', 3_700)
    await h.drain()
    expect(h.steps('tm').at(-1)).toBe(3_584 + HIGH)
    // Step 4,352 stands in the reply that ends at 4,607, under the low mark.
    h.head('tm', 4_352)
    await h.drain()
    expect(h.steps('tm').at(-1)).toBe(4_607 + HIGH)
    // No step is lost across a pause and a resume.
    expect(h.steps('tm')).toEqual(range(1, 4_607 + HIGH))
    expect(h.streams.mode('tm')).toBe('follow')
  })

  /**
   * **THE PAGE'S RING, FED WHAT THE ENGINE RECORDS PAST A PAUSED HEAD**: the high mark past it costs only the oldest
   * frames, so the head keeps its frame with `◀` live, where an engine that recorded a window on would leave the head
   * on the oldest frame kept.
   */
  it("a paused, shown leg whose engine fills to its high mark keeps its head's frame in the page's ring", async () => {
    const h = await filled({ tm: cursor(10 * WINDOW) })
    const ring = new History<number>(HISTORY_BYTES, LOOKAHEAD_HIGH)
    ring.push(0, FRAME)
    for (const step of h.steps('tm')) ring.push(step, FRAME)
    ring.seek(WINDOW - 1)
    const fill = h.steps('tm').length
    h.head('tm', WINDOW - 1)
    await h.drain()
    for (const step of h.steps('tm').slice(fill)) ring.push(step, FRAME)
    expect({ step: ring.currentStep, current: ring.current, oldest: ring.oldestStep }).toEqual({
      step: WINDOW - 1,
      current: WINDOW - 1,
      oldest: HIGH - 1,
    })
    expect(h.steps('tm').at(-1)).toBe(WINDOW - 1 + HIGH)
  })

  /**
   * **A HEAD INSIDE A REPLY THAT HOLDS MOST OF THE WINDOW** (spec §5.3, §6): the lookahead counts from that reply's
   * end, so after ▶ onto step 1 of a first fill whose first chunk holds 15/16 of the window, as a λ term charged
   * 120 KiB a step does, the engine records the high mark past step 256 and the frames before the newest pass the
   * window. A ring of the window, fed what the page is, keeps step 1 under its head: the head's reply, the high mark
   * and a frame.
   */
  it("a head inside a reply that holds most of the window keeps its frame in the page's ring", async () => {
    const size = (HISTORY_BYTES * 15) / 16 / RECORD_CHUNK
    const h = await filled({ lambda: cursor(10 * WINDOW, { size }) })
    const ring = new History<number>(HISTORY_BYTES)
    const fill = h.steps('lambda').length
    ring.push(0, size)
    for (const step of h.steps('lambda')) ring.push(step, size)
    ring.forward()
    h.head('lambda', 1)
    await h.drain()
    for (const step of h.steps('lambda').slice(fill)) ring.push(step, size)
    expect(h.steps('lambda').at(-1), 'precondition: the high mark recorded past the reply that holds step 1').toBe(
      RECORD_CHUNK + Math.ceil(LOOKAHEAD_HIGH / size),
    )
    expect({ step: ring.currentStep, current: ring.current, oldest: ring.oldestStep }).toEqual({
      step: 1,
      current: 1,
      oldest: 1,
    })
    expect(ring.length * size, 'the ring: the reply from step 1, the high mark and a frame').toBeLessThanOrEqual(
      RECORD_CHUNK * size + LOOKAHEAD_HIGH + size,
    )
  })

  /**
   * **SEEKS BACK IN A ROW, EACH BEFORE THE REFILL IT RACED LANDS** (spec §5.3): ⏵ plays to the frontier, the engine
   * records the high mark past it, and the head is sought back to the oldest frame before those frames come. One race
   * is within one slack, the high mark and a frame, so ⏵ playing back up the ring evicts nothing; after the second,
   * it evicts back to one slack past the window. The ring never holds more than two slacks past the window.
   */
  it("seeks back in a row, each racing a refill, keep the page's ring within the window and two slacks", async () => {
    const h = await filled({ tm: cursor(10 * WINDOW) })
    const ring = new History<number>(HISTORY_BYTES, LOOKAHEAD_HIGH)
    ring.push(0, FRAME)
    for (const step of h.steps('tm')) ring.push(step, FRAME)
    const walked: number[] = []
    let most = 0
    for (let race = 0; race < 4; race += 1) {
      while (ring.forward());
      walked.push(ring.oldestStep)
      const seen = h.steps('tm').length
      h.head('tm', ring.currentStep)
      await h.drain()
      ring.toStart()
      for (const step of h.steps('tm').slice(seen)) ring.push(step, FRAME)
      expect(h.steps('tm').length, `precondition: race ${race + 1}'s refill recorded the high mark`).toBe(seen + HIGH)
      most = Math.max(most, ring.length)
      h.head('tm', ring.currentStep)
      await h.drain()
    }
    // A WALK LEAVES `WINDOW + HIGH + 2` FRAMES: those before the newest fit the window and a slack of `HIGH + 1`.
    expect(walked, 'the oldest step kept once ⏵ has played back up to the frontier, before each race').toEqual([
      0,
      0,
      HIGH - 2,
      2 * HIGH - 2,
    ])
    expect(most * FRAME).toBeLessThanOrEqual(HISTORY_BYTES + 2 * (LOOKAHEAD_HIGH + FRAME))
  })

  it('a refilling leg behind its frontier is served before a leg waiting at its frontier', async () => {
    const h = await filled({ lambda: cursor(10 * WINDOW), tm: cursor(10 * WINDOW) })
    const seen = h.events.length
    // TM refills from under its low mark, behind its frontier.
    h.head('tm', 3_500)
    // λ's head stands one reply behind its frontier, on the last step of the reply before its newest: its lookahead is
    // that newest reply's charge, and it waits at its frontier.
    h.head('lambda', WINDOW - RECORD_CHUNK)
    await h.drain()
    const after = h.events.slice(seen)
    const firstLambda = after.findIndex((e) => e.startsWith('lambda'))
    const lastTm = after.findLastIndex((e) => e.startsWith('tm'))
    expect(after.filter((e) => e.startsWith('tm'))).toEqual([
      'tm@0 4096..4351 null',
      'tm@0 4352..4607 null',
      'tm@0 4608..4608 null',
    ])
    expect(lastTm).toBeLessThan(firstLambda)
    expect(h.steps('lambda').at(-1)).toBe(WINDOW - RECORD_CHUNK + HIGH)
  })

  it('a later first fill waits behind a leg refilling from under its low mark', async () => {
    const h = await filled({ lambda: cursor(10 * WINDOW), tm: cursor(10 * WINDOW) })
    const seen = h.events.length
    h.head('tm', 3_500)
    const rewound = h.streams.rewind(GEN, 'lambda', 1, () => {})
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    const after = h.events.slice(seen)
    const firstFill = after.findIndex((e) => e.startsWith('lambda@1'))
    const lastTm = after.findLastIndex((e) => e.startsWith('tm'))
    expect(lastTm).toBeLessThan(firstFill)
    expect(h.steps('tm').at(-1)).toBe(3_584 + HIGH)
    expect(h.steps('lambda', 1)).toEqual(range(0, WINDOW - 1))
  })

  it('a head of an older epoch is dropped', async () => {
    const h = await filled({ tm: cursor(10 * WINDOW) })
    const rewound = h.streams.rewind(GEN, 'tm', 1, () => {})
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    const fill = h.steps('tm', 1)
    expect(fill).toEqual(range(0, WINDOW - 1))
    h.head('tm', WINDOW - 1, { playing: true }, 0)
    await h.drain()
    expect(h.steps('tm', 1)).toEqual(fill)
    expect(h.streams.mode('tm')).toBe('follow')
    // The same head at the leg's epoch refills it.
    h.head('tm', WINDOW - 1, { playing: true }, 1)
    await h.drain()
    expect(h.steps('tm', 1).at(-1)).toBe(WINDOW - 1 + HIGH)
  })
})

describe('Streams, the cap', () => {
  it('`play-past-cap` raises the cap at each hit while playing and shown, posting no `done`', async () => {
    const tm = cursor(10 * WINDOW, { cap: 4_500, raise: 300 })
    const h = await filled({ tm })
    h.head('tm', WINDOW - 1, { playing: true })
    expect(h.streams.mode('tm')).toBe('play-past-cap')
    await h.drain()
    // Hits at 4,500, 4,800 and 5,100 on the way to the high mark.
    expect(tm.raises).toBe(3)
    expect(h.steps('tm')).toEqual(range(1, WINDOW - 1 + HIGH))
    expect(h.dones('tm').every((d) => d === null)).toBe(true)
    expect(h.results).toEqual([GEN])
  })

  it('a head with `shown: false` returns the leg to `follow`, which stops at the cap', async () => {
    const tm = cursor(10 * WINDOW, { cap: 4_500, raise: 300 })
    const h = await filled({ tm })
    h.head('tm', WINDOW - 1, { playing: true })
    await h.drain()
    expect(tm.raises).toBe(3)
    h.head('tm', WINDOW - 1 + HIGH, { playing: true, shown: false })
    expect(h.streams.mode('tm')).toBe('follow')
    await h.drain()
    expect(tm.raises).toBe(3)
    expect(h.steps('tm').at(-1)).toBe(5_400)
    expect(h.dones('tm').at(-1)).toBe('capped')
    expect(h.streams.mode('tm')).toBe('follow')
  })

  it('`continue` raises a capped leg once and returns it to `follow`', async () => {
    const tm = cursor(10 * WINDOW, { cap: 6_000 })
    const h = await filled({ lambda: cursor(10 * WINDOW), tm })
    h.streams.run(GEN, 'tm', 0, null)
    await h.pace('tm')
    expect(h.dones('tm').at(-1)).toBe('capped')
    // Any other leg is left as it is.
    h.streams.continue(GEN, 'lambda', 0)
    expect(h.streams.mode('lambda')).toBe('follow')
    h.head('tm', 6_000)
    await h.drain()
    expect(h.steps('tm').at(-1)).toBe(6_000)
    h.streams.continue(GEN, 'tm', 0)
    expect(h.streams.mode('tm')).toBe('follow')
    await h.drain()
    expect(tm.raises).toBe(1)
    expect(h.steps('tm')).toEqual(range(1, 6_000 + HIGH))
    expect(h.dones('tm').at(-1)).toBeNull()
    expect(h.steps('lambda').at(-1)).toBe(WINDOW - 1)
  })
})

describe('Streams, run and stop', () => {
  it('a run pauses once its lookahead past the last head reaches the high mark, and records on after a head under the low mark', async () => {
    const h = await filled({ tm: cursor(100 * WINDOW) })
    // The page's head on the first fill's newest step, which `startRun` reports with the run.
    h.head('tm', WINDOW - 1)
    h.streams.run(GEN, 'tm', 0, null)
    await h.drain()
    expect(h.steps('tm').at(-1)).toBe(WINDOW - 1 + HIGH)
    expect(h.streams.mode('tm')).toBe('run')
    // Step 4,400 stands in the reply that ends at step 4,607, the low mark behind the newest: still paused.
    h.head('tm', 4_400)
    await h.drain()
    expect(h.steps('tm').at(-1)).toBe(WINDOW - 1 + HIGH)
    // Step 4,608 stands in the reply that ends at 4,863, under the low mark.
    h.head('tm', 4_608)
    await h.drain()
    expect(h.steps('tm').at(-1)).toBe(4_863 + HIGH)
    expect(h.steps('tm')).toEqual(range(1, 4_863 + HIGH))
    expect(h.streams.mode('tm')).toBe('run')
  })

  it('`run` records to the end, leaving `ended`', async () => {
    const h = await filled({ tm: cursor(10_000) })
    h.streams.run(GEN, 'tm', 0, null)
    expect(h.streams.mode('tm')).toBe('run')
    await h.pace('tm')
    expect(h.steps('tm')).toEqual(range(1, 10_000))
    expect(h.dones('tm').at(-1)).toBe('ended')
    expect(h.streams.mode('tm')).toBe('ended')
    expect(h.results).toEqual([GEN, GEN])
  })

  it('`run` stops at the cap without raising it, leaving `follow` with `capped`', async () => {
    const tm = cursor(10 * WINDOW, { cap: 6_000 })
    const h = await filled({ tm })
    h.streams.run(GEN, 'tm', 0, null)
    await h.pace('tm')
    expect(tm.raises).toBe(0)
    expect(h.steps('tm')).toEqual(range(1, 6_000))
    expect(h.dones('tm').at(-1)).toBe('capped')
    expect(h.streams.mode('tm')).toBe('follow')
    expect(h.results).toEqual([GEN, GEN])
    // A run on a capped leg records nothing.
    h.streams.run(GEN, 'tm', 0, null)
    await h.pace('tm')
    expect(h.steps('tm').at(-1)).toBe(6_000)
    expect(tm.raises).toBe(0)
  })

  it('`run` stops at `to`', async () => {
    const h = await filled({ tm: cursor(10 * WINDOW) })
    h.streams.run(GEN, 'tm', 0, 5_000)
    await h.pace('tm')
    // The run's last chunk ends on `to`; the leg then follows the head it last heard of, to its high mark.
    expect(h.posts.map((p) => (p.frames as readonly { step: number }[]).at(-1)?.step)).toContain(5_000)
    expect(h.steps('tm')).toEqual(range(1, h.steps('tm').at(-1) ?? 0))
    // No `done` and no `result` at `to`: the run did not end, it reached a step.
    expect(h.dones('tm').every((d) => d === null)).toBe(true)
    expect(h.results).toEqual([GEN])
    expect(h.streams.mode('tm')).toBe('follow')
  })

  it('a run with a playing, shown head stops at the cap and does not raise it, and a new head raises it', async () => {
    const tm = cursor(10 * WINDOW, { cap: 6_000 })
    const h = await filled({ tm })
    h.head('tm', WINDOW - 1, { playing: true })
    h.streams.run(GEN, 'tm', 0, null)
    expect(h.streams.mode('tm')).toBe('run')
    await h.pace('tm', { playing: true })
    expect(tm.raises).toBe(0)
    expect(h.steps('tm')).toEqual(range(1, 6_000))
    expect(h.dones('tm').at(-1)).toBe('capped')
    expect(h.streams.mode('tm')).toBe('follow')
    expect(h.results).toEqual([GEN, GEN])
    h.head('tm', 6_000, { playing: true })
    expect(tm.raises).toBe(1)
    expect(h.streams.mode('tm')).toBe('play-past-cap')
  })

  it('a `run` or a `stop` of another generation or epoch changes nothing', async () => {
    const h = await filled({ tm: cursor(100 * WINDOW) })
    h.streams.run(GEN - 1, 'tm', 0, null)
    h.streams.run(GEN, 'tm', 1, null)
    expect(h.streams.mode('tm')).toBe('follow')
    await h.drain()
    expect(h.steps('tm').at(-1)).toBe(WINDOW - 1)
    h.streams.run(GEN, 'tm', 0, null)
    await h.release(2)
    h.streams.stop(GEN - 1, 'tm', 0)
    h.streams.stop(GEN, 'tm', 1)
    expect(h.streams.mode('tm')).toBe('run')
    h.streams.stop(GEN, 'tm', 0)
    expect(h.streams.mode('tm')).toBe('follow')
  })

  it('`stop` ends a run between chunks', async () => {
    const h = await filled({ tm: cursor(100 * WINDOW) })
    h.head('tm', WINDOW - 1)
    h.streams.run(GEN, 'tm', 0, null)
    await h.release(3)
    const posted = h.posts.length
    // The run was recording past the first fill when the stop came.
    expect(h.streams.mode('tm')).toBe('run')
    expect(h.steps('tm').at(-1)).toBeGreaterThan(WINDOW - 1)
    h.streams.stop(GEN, 'tm', 0)
    expect(h.streams.mode('tm')).toBe('follow')
    await h.drain()
    expect(h.posts).toHaveLength(posted)
  })
})

describe('Streams, results', () => {
  it('a `result` after the first fills and at any `done`, none for `continue` alone', async () => {
    const h = await filled({ lambda: cursor(100), tm: cursor(10 * WINDOW, { cap: 6_000 }) })
    // λ ended inside its first fill, and the build posted one `result`, after TM's fill.
    expect(h.dones('lambda')).toEqual(['ended'])
    expect(h.results).toEqual([GEN])
    expect(h.events.at(-1)).toBe(`result ${GEN}`)
    expect(h.events.at(-2)).toBe('tm@0 3841..4095 null')
    h.streams.run(GEN, 'tm', 0, null)
    await h.pace('tm')
    expect(h.results).toEqual([GEN, GEN])
    h.streams.continue(GEN, 'tm', 0)
    await h.drain()
    expect(h.results).toEqual([GEN, GEN])
  })

  it('the first frame after a rewind is step 0, and its fill posts no `result`', async () => {
    const tm = cursor(3 * WINDOW)
    const h = await filled({ tm })
    const seen = h.events.length
    const rewound = h.streams.rewind(GEN, 'tm', 1, () => {
      h.events.push(`hold at ${tm.at}`)
    })
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    expect(h.events.slice(seen, seen + 3)).toEqual([
      `hold at ${WINDOW - 1}`,
      `rewind tm from ${WINDOW - 1}`,
      `tm@1 0..${RECORD_CHUNK} null`,
    ])
    expect(h.steps('tm', 1)).toEqual(range(0, WINDOW - 1))
    expect(h.epoch.tm).toBe(1)
    expect(h.results).toEqual([GEN])
    expect(h.streams.mode('tm')).toBe('follow')
    expect(h.streams.filling().tm).toBe(false)
  })
})

describe('Streams, generations and epochs', () => {
  it('a chunk whose generation moved posts nothing', async () => {
    const h = harness({ tm: cursor(10 * WINDOW) })
    void h.build()
    const posted = h.posts.length
    h.live.gen = GEN + 1
    await h.drain()
    expect(h.posts).toHaveLength(posted)
    expect(h.failures).toEqual([])
  })

  it("a chunk whose leg's epoch moved posts nothing", async () => {
    const h = harness({ tm: cursor(10 * WINDOW) })
    void h.build()
    const posted = h.posts.length
    // A request the engine did not take raised the leg's epoch, as a `clif` request raises the CLIF leg's.
    h.epoch.tm = 1
    await h.drain()
    expect(h.posts).toHaveLength(posted)
    expect(h.failures).toEqual([])
  })

  it("`fresh` records only at the leg's epoch, which the host's raise sets", async () => {
    const h = await filled({ clif: cursor(10 * WINDOW) })
    expect(h.results).toEqual([GEN])
    const clif = h.legOf('clif')
    // What a `clif` request does to the worker's record before it builds the stepper.
    h.epoch.clif = 2
    await h.streams.fresh(GEN, clif, 1)
    await h.drain()
    expect(h.posts).toEqual([])
    const fresh = h.streams.fresh(GEN, clif, 2)
    await h.drain()
    expect(await settled(fresh)).toBe(true)
    expect(h.steps('clif', 2)).toEqual(range(0, WINDOW - 1))
    expect(h.results).toEqual([GEN, GEN])
  })

  it('a rewind to no newer epoch records nothing', async () => {
    const h = await filled({ tm: cursor(10 * WINDOW) })
    const rewound = h.streams.rewind(GEN, 'tm', 1, () => {})
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    const posted = h.posts.length
    let held = false
    await h.streams.rewind(GEN, 'tm', 1, () => {
      held = true
    })
    await h.drain()
    expect(held).toBe(false)
    expect(h.posts).toHaveLength(posted)
  })
})

describe('Streams, the λ memory limit', () => {
  it("memory over the limit and past the mark ends λ with `memory-limit` in that chunk's reply", async () => {
    const h = harness({ lambda: cursor(10 * WINDOW) })
    void h.build()
    h.memory.bytes = LAMBDA_MEMORY_LIMIT + 1
    await h.drain()
    expect(h.events.slice(1)).toEqual([
      `lambda@0 1..${RECORD_CHUNK} null`,
      `lambda@0 ${RECORD_CHUNK + 1}..${2 * RECORD_CHUNK} memory-limit`,
      `result ${GEN}`,
    ])
    expect(h.streams.mode('lambda')).toBe('ended')
  })

  it('memory over the limit at the mark records on, so a rewound leg records again', async () => {
    const h = harness({ lambda: cursor(10 * WINDOW) })
    h.memory.bytes = LAMBDA_MEMORY_LIMIT + MIB
    void h.build()
    await h.drain()
    expect(h.steps('lambda')).toEqual(range(1, WINDOW - 1))
    expect(h.dones('lambda').every((d) => d === null)).toBe(true)
    h.memory.bytes = LAMBDA_MEMORY_LIMIT + 2 * MIB
    h.head('lambda', WINDOW - 1)
    await h.drain()
    expect(h.dones('lambda').at(-1)).toBe('memory-limit')
    const rewound = h.streams.rewind(GEN, 'lambda', 1, () => {})
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    expect(h.steps('lambda', 1)).toEqual(range(0, WINDOW - 1))
    expect(h.posts.filter((p) => p.epoch === 1).every((p) => p.done === null)).toBe(true)
  })
})

/**
 * The λ leg forgets the checkpoints below the oldest step the page's ring keeps (spec §5.5, call 26): after each chunk,
 * below the latest head's `oldest` under the leg's epoch, and below step 0 before any.
 */
describe('Streams, forgetting below the oldest step', () => {
  const lambdaPosts = (h: ReturnType<typeof harness>, epoch: number) =>
    h.posts.filter((p) => p.leg === 'lambda' && p.epoch === epoch)

  it("after each λ chunk the leg forgets below its head's oldest step, not its step", async () => {
    const h = await filled({ lambda: cursor(10 * WINDOW) })
    expect(
      h.forgets.map((f) => f.step),
      'before any head, below step 0',
    ).toEqual(lambdaPosts(h, 0).map(() => 0))
    const mark = h.forgets.length
    const from = h.posts.length
    h.head('lambda', WINDOW - 1, { oldest: 1_000 })
    await h.drain()
    const after = h.posts.slice(from)
    expect(after.length, 'precondition: the head brought λ chunks').toBeGreaterThan(0)
    // EVERY CHUNK FORGETS, BEFORE THE NEXT ONE RECORDS (spec §5.5, call 26): checkpoints are most of what a long λ run
    // holds, and those below a floor that moved wait on no later chunk to go.
    expect(h.forgets.slice(mark)).toEqual(after.map((_, i) => ({ step: 1_000, posted: from + i + 1 })))
  })

  /** **A HEAD DURING A RUN MOVES THE FLOOR TOO**: `⏭` records on with no pause, unseen or not, and makes checkpoints. */
  it("a head during a run moves the floor for the run's chunks", async () => {
    const h = await filled({ lambda: cursor(10 * WINDOW) })
    h.streams.run(GEN, 'lambda', 0, null)
    expect(h.streams.mode('lambda'), 'precondition: ⏭ runs').toBe('run')
    const mark = h.forgets.length
    const from = h.posts.length
    h.head('lambda', WINDOW - 1, { oldest: 1_000 })
    await h.drain()
    const after = h.posts.slice(from)
    expect(after.length, 'precondition: the run brought λ chunks').toBeGreaterThan(0)
    expect(h.forgets.slice(mark).map((f) => f.step)).toEqual(after.map(() => 1_000))
  })

  it('a head of an older epoch moves no floor', async () => {
    const h = await filled({ lambda: cursor(10 * WINDOW) })
    h.head('lambda', WINDOW - 1, { oldest: 1_000 })
    await h.drain()
    expect(h.forgets.at(-1)?.step, 'precondition: the head moved the floor').toBe(1_000)
    const mark = h.forgets.length
    const rewound = h.streams.rewind(GEN, 'lambda', 1, () => {})
    h.head('lambda', WINDOW - 1, { oldest: 2_000 }, 0)
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    expect(lambdaPosts(h, 1).length, 'precondition: the rewound fill recorded').toBeGreaterThan(0)
    expect(h.forgets.slice(mark).map((f) => f.step)).toEqual(lambdaPosts(h, 1).map(() => 0))
  })
})

/**
 * **AN END THAT COUNTS NO STEP POSTS THE CURSOR'S FRAME AS IT ENDED, IN THE NEWEST FRAME'S PLACE.** A fake rxm leg,
 * one `compiled` starts, that `faults` ends the way a clif trap does: its last step's frame still calls its own step
 * next, the step that fails moves nothing, and only a frame read after it says nothing runs next. Wherever that newest
 * frame was posted, in the ending chunk, an earlier one or as `compiled`'s step 0, the ring the page builds ends on the
 * end's frame, at the run's last step, with no step twice.
 */
describe('Streams, the end’s own frame', () => {
  /** Every step from 0 to `last`, each running itself next, the last running nothing. */
  const ended = (last: number): [number, number | null][] =>
    range(0, last).map((step) => [step, step === last ? null : step])

  it('in the chunk that took the step before it', async () => {
    const h = await filled({ rxm: cursor(10, { faults: true }) })
    expect(h.events).toContain('rxm@0 1..10 ended')
    expect(h.endFrames('rxm')).toEqual([[10, null]])
    expect(h.ring('rxm')).toEqual(ended(10))
  })

  it('after a first fill that closed at its window', async () => {
    const h = await filled({ rxm: cursor(WINDOW - 1, { faults: true }) })
    expect(h.dones('rxm').at(-1)).toBeNull()
    h.head('rxm', WINDOW - 1)
    await h.drain()
    expect(h.events.at(-2)).toBe('rxm@0 - ended')
    expect(h.endFrames('rxm').at(-1)).toEqual([WINDOW - 1, null])
    expect(h.ring('rxm')).toEqual(ended(WINDOW - 1))
  })

  it('after a chunk that closed at the high mark', async () => {
    const h = await filled({ rxm: cursor(WINDOW - 1 + HIGH, { faults: true }) })
    h.head('rxm', WINDOW - 1)
    await h.drain()
    expect(h.steps('rxm').at(-1)).toBe(WINDOW - 1 + HIGH)
    expect(h.dones('rxm').at(-1), 'paused at the high mark, its end not yet met').toBeNull()
    h.head('rxm', WINDOW - 1 + HIGH)
    await h.drain()
    expect(h.events.at(-2)).toBe('rxm@0 - ended')
    expect(h.ring('rxm')).toEqual(ended(WINDOW - 1 + HIGH))
  })

  it('after a chunk that closed at `RECORD_CHUNK` steps', async () => {
    const h = await filled({ rxm: cursor(WINDOW - 1 + RECORD_CHUNK, { faults: true }) })
    h.head('rxm', WINDOW - 1)
    await h.drain()
    const last = WINDOW - 1 + RECORD_CHUNK
    expect(h.events.slice(-3, -1)).toEqual([`rxm@0 ${WINDOW}..${last} null`, 'rxm@0 - ended'])
    expect(h.ring('rxm')).toEqual(ended(last))
  })

  it('right after step 0, in `compiled`’s frame’s place', async () => {
    const h = await filled({ rxm: cursor(0, { faults: true }) })
    expect(h.events).toContain('rxm@0 - ended')
    expect(h.endFrames('rxm')).toEqual([[0, null]])
    expect(h.ring('rxm')).toEqual([[0, null]])
  })

  it('after a rewind, in the place of the frame its own chunk opened with', async () => {
    const h = await filled({ rxm: cursor(0, { faults: true }) })
    await h.streams.rewind(GEN, 'rxm', 1, () => undefined)
    await h.drain()
    expect(h.posts.filter((p) => p.epoch === 1).map((p) => [p.frames, p.endFrame])).toEqual([
      [[{ step: 0, next: 0 }], { step: 0, next: null }],
    ])
  })

  it('none for a step cap, which a raise resumes, nor for a leg that reads no end frame', async () => {
    const h = await filled({ rxm: cursor(100, { cap: 5, faults: true }), tm: cursor(10) })
    expect(h.dones('rxm')).toEqual(['capped'])
    expect(h.endFrames('rxm')).toEqual([null])
    expect(h.ring('rxm').at(-1)).toEqual([5, 5])
    expect(h.dones('tm')).toEqual(['ended'])
    expect(h.endFrames('tm')).toEqual([null])
  })
})
