import { describe, expect, it } from 'vitest'
import { DEFAULT_RXM_KEY, defaultClifKey, defaultTmKey, LAMBDA_KEY, type LegKey, legOfKey } from '../../src/flag-keys'
import { History } from '../../src/history'
import {
  type FramesReply,
  HISTORY_BYTES,
  LAMBDA_MEMORY_LIMIT,
  type Leg,
  type LegFrame,
  lookahead,
  RECORD_CHUNK,
  type RecordEnd,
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
const MARKS = lookahead(HISTORY_BYTES)
const HIGH = MARKS.high / FRAME
const LOW = MARKS.low / FRAME
const GEN = 1
const MIB = 1024 * 1024

/**
 * A cursor: where it stands, its length, the cap a step stops at and how far a raise moves it, a step that throws,
 * what each of its frames is charged, and its leg's budget.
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
  readonly budget: number
  /**
   * Whether the run ends as a clif trap does: the step that fails at its end counts none and moves nothing, but the
   * cursor's frame says from then on that nothing runs next, and the leg reads that frame at its end (`endFrame`).
   */
  readonly faults: boolean
  /** The steps its frames are inside a setup at, both included, or `null` for a leg whose kind has no setups. */
  readonly setup: readonly [from: number, to: number] | null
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
  budget: HISTORY_BYTES,
  faults: false,
  setup: null,
  over: false,
  ...over,
})

/** Every step from `from` to `to`, both included. */
const range = (from: number, to: number): number[] => Array.from({ length: to - from + 1 }, (_, i) => from + i)

/** One macrotask, by which every microtask queued before it has run. */
const tick = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0))

const TM = defaultTmKey('unary', null)
const TM_BIN = defaultTmKey('binary', null)
const RXM = DEFAULT_RXM_KEY
const RXM_OPT = 'rxm:1f'
const CLIF = defaultClifKey('as-built')
const CLIF_OPT = defaultClifKey('optimized')

function harness(cursors: Partial<Record<LegKey, Cursor>>, order?: readonly LegKey[]) {
  const keys: readonly LegKey[] = order ?? Object.keys(cursors)
  const buildKeys: readonly LegKey[] = [
    LAMBDA_KEY,
    RXM,
    TM,
    ...keys.filter((k) => legOfKey(k) !== 'clif' && legOfKey(k) !== 'asm'),
  ]
  const uniqueBuildKeys = order ? [...order] : [...new Set(buildKeys)]
  const live = { gen: GEN }
  const events: string[] = []
  const posts: FramesReply[] = []
  const results: number[] = []
  const failures: [LegKey, number, unknown][] = []
  /** Each `forget` of the λ leg: the step it forgets below, and how many posts had gone before it. */
  const forgets: { step: number; posted: number }[] = []
  const yields: (() => void)[] = []
  const memory = { bytes: 64 * MIB }
  const epochs: Record<LegKey, number> = {}
  /** What the host does as it is told a key failed, before it returns to the engine. */
  const hooks: { failed?: (key: LegKey) => void } = {}
  const host: StreamHost = {
    epoch: (key) => epochs[key] ?? 0,
    owns: (gen) => gen === live.gen,
    post: (reply) => {
      posts.push(reply)
      const steps = (reply.frames as readonly { step: number }[]).map((f) => f.step)
      const span = steps.length === 0 ? '-' : `${steps[0]}..${steps.at(-1)}`
      events.push(`${reply.key}@${reply.epoch} ${span} ${reply.done}`)
    },
    yieldToEventLoop: () => new Promise<void>((resolve) => yields.push(resolve)),
    memory: () => memory.bytes,
    result: (gen) => {
      results.push(gen)
      events.push(`result ${gen}`)
    },
    failed: (key, gen, thrown) => {
      failures.push([key, gen, thrown])
      events.push(`failed ${key}`)
      hooks.failed?.(key)
    },
  }
  const streams = new Streams(host)

  /** Leg `key` over its cursor, which a key given no cursor has but did not compile. */
  const legOf = <K extends Leg>(key: LegKey): RecordLeg<K, Cursor> => {
    const leg = legOfKey(key) as K
    const c = cursors[key] ?? cursor(0)
    const { setup } = c
    return {
      key,
      leg,
      budget: c.budget,
      handle: (gen) => (gen === live.gen ? c : null),
      available: () => cursors[key] !== undefined,
      frame: (x) => ({ step: x.at, next: x.over ? null : x.at }) as unknown as LegFrame[K],
      bytes: () => c.size,
      step: (x) => {
        if (x.at === x.throwAt) throw new Error(`${key} threw at step ${x.at}`)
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
        events.push(`rewind ${key} from ${x.at}`)
        x.at = 0
        x.over = false
      },
      ...(c.faults
        ? { endFrame: (x: Cursor) => ({ step: x.at, next: x.over ? null : x.at }) as unknown as LegFrame[K] }
        : {}),
      ...(setup === null
        ? {}
        : {
            inside: (frame: LegFrame[K]) => {
              const { step } = frame as { step: number }
              return step >= setup[0] && step <= setup[1]
            },
          }),
      ...(leg === 'lambda'
        ? { forget: (_: Cursor, step: number) => forgets.push({ step, posted: posts.length }) }
        : {}),
    }
  }

  const at = (first: Record<LegKey, LegFrame[Leg] | null>, key: LegKey) => {
    const frame = first[key] as { step: number } | null | undefined
    return frame == null ? '-' : String(frame.step)
  }

  return {
    live,
    events,
    posts,
    results,
    failures,
    forgets,
    memory,
    epochs,
    hooks,
    streams,
    legOf,
    build: () =>
      streams.build(
        GEN,
        uniqueBuildKeys.map((key) => legOf(key)),
        (first) => events.push(`compiled ${uniqueBuildKeys.map((key) => `${key} ${at(first, key)}`).join(', ')}`),
      ),
    head: (key: LegKey, step: number, over: Partial<HeadAt> = {}, epoch = 0) =>
      streams.head(GEN, key, epoch, { step, playing: false, shown: true, oldest: 0, ...over }),
    rewind: (key: LegKey, epoch: number, hold: () => void = () => {}) =>
      streams.rewind(GEN, key, epoch, () => {
        epochs[key] = epoch
        hold()
      }),
    /** Every step `key`'s posts carried, in order, of `epoch` alone when given. */
    steps: (key: LegKey, epoch?: number): number[] =>
      posts
        .filter((p) => p.key === key && (epoch === undefined || p.epoch === epoch))
        .flatMap((p) => (p.frames as readonly { step: number }[]).map((f) => f.step)),
    /**
     * `key`'s lookahead in frames from a head on `step`, read off every post it made, where the engine's books drop
     * the replies more than a window behind the newest: the two agree only for a head within a window of the newest.
     */
    lookahead: (key: LegKey, step: number): number => {
      const lasts = posts
        .filter((p) => p.key === key && p.frames.length > 0)
        .map((p) => (p.frames as readonly { step: number }[]).at(-1)?.step ?? Number.NaN)
      return (lasts.at(-1) ?? Number.NaN) - (lasts.find((s) => s >= step) ?? Number.NaN)
    },
    dones: (key: LegKey): (RecordEnd | null)[] => posts.filter((p) => p.key === key).map((p) => p.done),
    /** Each post's end frame, as `[step, next]`, or `null` for a post with none. */
    endFrames: (key: LegKey): ([number, number | null] | null)[] =>
      posts
        .filter((p) => p.key === key)
        .map((p) => {
          const f = p.endFrame as { step: number; next: number | null } | undefined
          return f === undefined ? null : [f.step, f.next]
        }),
    /**
     * `key`'s frames as the page's ring holds them, as `[step, next]`: the step-0 frame `compiled` carries, then
     * each post's frames pushed and its end frame put in the newest's place, as the `frames` arm does.
     */
    ring: (key: LegKey): [number, number | null][] => {
      const hist = new History<{ step: number; next: number | null }>(Number.POSITIVE_INFINITY)
      hist.push({ step: 0, next: 0 }, FRAME)
      for (const p of posts.filter((p) => p.key === key)) {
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
     * Let yields go as `drain` does, and while `key` runs, a head on its newest step before each, as the page reports
     * its head after every frames reply of a run (spec §5.7).
     */
    pace: async (key: LegKey, over: Partial<HeadAt> = {}, limit = 2_000) => {
      await tick()
      for (let n = 0; ; n += 1) {
        const newest = posts
          .filter((p) => p.key === key)
          .flatMap((p) => (p.frames as readonly { step: number }[]).map((f) => f.step))
          .at(-1)
        if (newest !== undefined && streams.mode(key) === 'run')
          streams.head(GEN, key, 0, { step: newest, playing: false, shown: true, oldest: 0, ...over })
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
async function filled(cursors: Partial<Record<LegKey, Cursor>>, order?: readonly LegKey[]) {
  const h = harness(cursors, order)
  const built = h.build()
  await h.drain()
  expect(await settled(built)).toBe(true)
  return h
}

describe('Streams, the first fills', () => {
  it('the first fill records one window from step 0 whatever the head says', async () => {
    const h = harness({ [TM]: cursor(10 * WINDOW) })
    const built = h.build()
    // A head that would hold a leg in `follow` at the high mark, `HIGH` frames on.
    h.head(TM, 0)
    expect(h.streams.filling()[TM]).toBe(true)
    await h.drain()
    expect(await settled(built)).toBe(true)
    expect(h.events[0]).toBe(`compiled ${LAMBDA_KEY} -, ${RXM} -, ${TM} 0`)
    expect(h.steps(TM)).toEqual(range(1, WINDOW - 1))
    expect(h.streams.filling()[TM]).toBe(false)
    expect(h.streams.mode(TM)).toBe('follow')
    expect(h.results).toEqual([GEN])
  })

  it("a leg's first fill stops at its own budget", async () => {
    const budget = HISTORY_BYTES / 2
    const h = await filled({ [RXM]: cursor(10 * WINDOW), [TM]: cursor(10 * WINDOW, { budget }) })
    expect(h.steps(RXM), 'the leg with a whole one').toEqual(range(1, WINDOW - 1))
    expect(h.steps(TM)).toEqual(range(1, WINDOW / 2 - 1))
    void h.rewind(TM, 1)
    await h.drain()
    expect(h.steps(TM, 1), 'after a rewind').toEqual(range(0, WINDOW / 2 - 1))

    const asked = harness({ [CLIF]: cursor(10 * WINDOW, { budget }) }, [])
    void asked.streams.fresh(GEN, asked.legOf(CLIF), 0)
    await asked.drain()
    expect(asked.steps(CLIF), 'asked for by itself').toEqual(range(0, WINDOW / 2 - 1))
  })

  it('no head, no refill', async () => {
    const h = await filled({ [TM]: cursor(10 * WINDOW) })
    expect(h.steps(TM).at(-1)).toBe(WINDOW - 1)
    expect(h.waiting()).toBe(0)
  })

  it('announces none for a leg that did not compile and records none of it, and a leg over at step 0 posts its end alone', async () => {
    const h = await filled({ [LAMBDA_KEY]: cursor(0), [TM]: cursor(1) })
    expect(h.events).toEqual([
      `compiled ${LAMBDA_KEY} 0, ${RXM} -, ${TM} 0`,
      `${LAMBDA_KEY}@0 - ended`,
      `${TM}@0 1..1 ended`,
      `result ${GEN}`,
    ])
    // A leg that did not compile takes no request: a rewind holds and raises nothing, and a run records nothing.
    let held = false
    await h.streams.rewind(GEN, RXM, 1, () => {
      held = true
    })
    h.streams.run(GEN, RXM, 0, null)
    h.streams.continue(GEN, RXM, 0)
    await h.drain()
    expect(held).toBe(false)
    expect(h.epochs[RXM] ?? 0).toBe(0)
    expect(h.posts.filter((p) => p.key === RXM)).toEqual([])
  })

  it("a cap inside the first fill ends it: `follow`, `done: 'capped'`, and the build's `result`", async () => {
    const tm = cursor(10 * WINDOW, { cap: 1_000 })
    const h = await filled({ [TM]: tm })
    expect(h.steps(TM)).toEqual(range(1, 1_000))
    expect(h.dones(TM).at(-1)).toBe('capped')
    expect(h.streams.filling()[TM]).toBe(false)
    expect(h.streams.mode(TM)).toBe('follow')
    expect(h.events.at(-1)).toBe(`result ${GEN}`)
    expect(h.results).toEqual([GEN])
    expect(tm.raises).toBe(0)
    expect(h.waiting()).toBe(0)
  })

  it('a playing, shown leg inside its first fill meets the cap and records on', async () => {
    const tm = cursor(10 * WINDOW, { cap: 1_000 })
    const h = harness({ [TM]: tm })
    const built = h.build()
    h.head(TM, 0, { playing: true })
    await h.drain()
    expect(await settled(built)).toBe(true)
    expect(tm.raises).toBe(1)
    expect(h.steps(TM)).toEqual(range(1, WINDOW - 1))
    expect(h.dones(TM).every((d) => d === null)).toBe(true)
    expect(h.streams.filling()[TM]).toBe(false)
    expect(h.streams.mode(TM)).toBe('play-past-cap')
  })

  it.each<RecordEnd>(['ended', 'depth-refused', 'stack-full', 'heap-full', 'memory-full'])(
    "a leg's own end `%s` is posted as it is, and nothing records it further",
    async (end) => {
      const tm = cursor(100, { finish: end })
      const h = await filled({ [TM]: tm })
      expect(h.dones(TM)).toEqual([end])
      expect(h.streams.mode(TM)).toBe('ended')
      h.streams.continue(GEN, TM, 0)
      h.streams.run(GEN, TM, 0, null)
      h.head(TM, 100, { playing: true })
      await h.drain()
      expect(tm.raises).toBe(0)
      expect(h.steps(TM)).toEqual(range(1, 100))
      expect(h.results).toEqual([GEN])
    },
  )

  it('a `run` taken during the first fill steps each step once', async () => {
    const h = harness({ [TM]: cursor(2 * WINDOW) })
    const built = h.build()
    h.streams.run(GEN, TM, 0, null)
    await h.pace(TM)
    expect(await settled(built)).toBe(true)
    expect(h.steps(TM)).toEqual(range(1, 2 * WINDOW))
    expect(h.dones(TM).at(-1)).toBe('ended')
  })

  it('a chunk that throws stops its leg, tells the host, and the other legs record on', async () => {
    const h = harness({
      [LAMBDA_KEY]: cursor(10 * WINDOW, { throwAt: 300 }),
      [RXM]: cursor(100),
      [TM]: cursor(10 * WINDOW),
    })
    const built = h.build()
    await h.drain()
    expect(await settled(built)).toBe(true)
    expect(h.failures.map(([key, gen, thrown]) => [key, gen, String(thrown)])).toEqual([
      [LAMBDA_KEY, GEN, `Error: ${LAMBDA_KEY} threw at step 300`],
    ])
    // The chunk that threw posted nothing.
    expect(h.steps(LAMBDA_KEY)).toEqual(range(1, RECORD_CHUNK))
    expect(h.streams.mode(LAMBDA_KEY)).toBe('ended')
    expect(h.streams.filling()[LAMBDA_KEY]).toBe(false)
    expect(h.steps(RXM)).toEqual(range(1, 100))
    expect(h.steps(TM)).toEqual(range(1, WINDOW - 1))
    expect(h.results, 'the fill a leg threw in owes no result').toEqual([])
  })

  it('a `fresh` fill whose chunk throws settles and owes no `result`', async () => {
    const h = await filled({ [TM]: cursor(100), [CLIF]: cursor(10 * WINDOW, { throwAt: 300 }) })
    const fresh = h.streams.fresh(GEN, h.legOf(CLIF), 0)
    await h.drain()
    expect(await settled(fresh)).toBe(true)
    expect(h.failures.map(([key]) => key)).toEqual([CLIF])
    expect(h.steps(CLIF)).toEqual(range(0, RECORD_CHUNK))
    expect(h.results).toEqual([GEN])
  })
})

describe('Streams, follow', () => {
  it('`follow` pauses at the high mark and resumes only once a head brings the lookahead under the low mark', async () => {
    const h = await filled({ [TM]: cursor(10 * WINDOW) })
    // Step 3,500 stands in the reply that ends at step 3,584, one frame short of `LOW` behind the frontier.
    h.head(TM, 3_500)
    await h.drain()
    expect(h.steps(TM).at(-1)).toBe(3_584 + HIGH)
    // From a head on step 3,700 the lookahead is between the marks, and the leg stays paused.
    expect(h.lookahead(TM, 3_700)).toBeGreaterThanOrEqual(LOW)
    expect(h.lookahead(TM, 3_700)).toBeLessThan(HIGH)
    h.head(TM, 3_700)
    await h.drain()
    expect(h.steps(TM).at(-1)).toBe(3_584 + HIGH)
    // Step 4,352 stands in the reply that ends at 4,607, under the low mark.
    h.head(TM, 4_352)
    await h.drain()
    expect(h.steps(TM).at(-1)).toBe(4_607 + HIGH)
    // No step is lost across a pause and a resume.
    expect(h.steps(TM)).toEqual(range(1, 4_607 + HIGH))
    expect(h.streams.mode(TM)).toBe('follow')
  })

  it('a leg pauses a quarter of its own budget ahead', async () => {
    const h = await filled({ [TM]: cursor(10 * WINDOW, { budget: HISTORY_BYTES / 2 }) })
    const last = WINDOW / 2 - 1
    h.head(TM, last)
    await h.drain()
    expect(h.steps(TM).at(-1)).toBe(last + WINDOW / 8)
    // The reply before the newest one leaves an eighth of the budget past it, which is not under the low mark.
    h.head(TM, last + 1)
    await h.drain()
    expect(h.steps(TM).at(-1), 'an eighth ahead').toBe(last + WINDOW / 8)
    h.head(TM, last + WINDOW / 8)
    await h.drain()
    expect(h.steps(TM).at(-1), 'under an eighth').toBe(last + WINDOW / 4)
  })

  /**
   * **THE PAGE'S RING, FED WHAT THE ENGINE RECORDS PAST A PAUSED HEAD**: the high mark past it costs only the oldest
   * frames, so the head keeps its frame with `◀` live, where an engine that recorded a window on would leave the head
   * on the oldest frame kept.
   */
  it("a paused, shown leg whose engine fills to its high mark keeps its head's frame in the page's ring", async () => {
    const h = await filled({ [TM]: cursor(10 * WINDOW) })
    const ring = new History<number>(HISTORY_BYTES, MARKS.high)
    ring.push(0, FRAME)
    for (const step of h.steps(TM)) ring.push(step, FRAME)
    ring.seek(WINDOW - 1)
    const fill = h.steps(TM).length
    h.head(TM, WINDOW - 1)
    await h.drain()
    for (const step of h.steps(TM).slice(fill)) ring.push(step, FRAME)
    expect({ step: ring.currentStep, current: ring.current, oldest: ring.oldestStep }).toEqual({
      step: WINDOW - 1,
      current: WINDOW - 1,
      oldest: HIGH - 1,
    })
    expect(h.steps(TM).at(-1)).toBe(WINDOW - 1 + HIGH)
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
    const h = await filled({ [LAMBDA_KEY]: cursor(10 * WINDOW, { size }) })
    const ring = new History<number>(HISTORY_BYTES)
    const fill = h.steps(LAMBDA_KEY).length
    ring.push(0, size)
    for (const step of h.steps(LAMBDA_KEY)) ring.push(step, size)
    ring.forward()
    h.head(LAMBDA_KEY, 1)
    await h.drain()
    for (const step of h.steps(LAMBDA_KEY).slice(fill)) ring.push(step, size)
    expect(h.steps(LAMBDA_KEY).at(-1), 'precondition: the high mark recorded past the reply that holds step 1').toBe(
      RECORD_CHUNK + Math.ceil(MARKS.high / size),
    )
    expect({ step: ring.currentStep, current: ring.current, oldest: ring.oldestStep }).toEqual({
      step: 1,
      current: 1,
      oldest: 1,
    })
    expect(ring.length * size, 'the ring: the reply from step 1, the high mark and a frame').toBeLessThanOrEqual(
      RECORD_CHUNK * size + MARKS.high + size,
    )
  })

  /**
   * **SEEKS BACK IN A ROW, EACH BEFORE THE REFILL IT RACED LANDS** (spec §5.3): ⏵ plays to the frontier, the engine
   * records the high mark past it, and the head is sought back to the oldest frame before those frames come. One race
   * is within one slack, the high mark and a frame, so ⏵ playing back up the ring evicts nothing; after the second,
   * it evicts back to one slack past the window. The ring never holds more than two slacks past the window.
   */
  it("seeks back in a row, each racing a refill, keep the page's ring within the window and two slacks", async () => {
    const h = await filled({ [TM]: cursor(10 * WINDOW) })
    const ring = new History<number>(HISTORY_BYTES, MARKS.high)
    ring.push(0, FRAME)
    for (const step of h.steps(TM)) ring.push(step, FRAME)
    const walked: number[] = []
    let most = 0
    for (let race = 0; race < 4; race += 1) {
      while (ring.forward());
      walked.push(ring.oldestStep)
      const seen = h.steps(TM).length
      h.head(TM, ring.currentStep)
      await h.drain()
      ring.toStart()
      for (const step of h.steps(TM).slice(seen)) ring.push(step, FRAME)
      expect(h.steps(TM).length, `precondition: race ${race + 1}'s refill recorded the high mark`).toBe(seen + HIGH)
      most = Math.max(most, ring.length)
      h.head(TM, ring.currentStep)
      await h.drain()
    }
    // A WALK LEAVES `WINDOW + HIGH + 2` FRAMES: those before the newest fit the window and a slack of `HIGH + 1`.
    expect(walked, 'the oldest step kept once ⏵ has played back up to the frontier, before each race').toEqual([
      0,
      0,
      HIGH - 2,
      2 * HIGH - 2,
    ])
    expect(most * FRAME).toBeLessThanOrEqual(HISTORY_BYTES + 2 * (MARKS.high + FRAME))
  })

  it('a refilling leg behind its frontier is served before a leg waiting at its frontier', async () => {
    const h = await filled({ [LAMBDA_KEY]: cursor(10 * WINDOW), [TM]: cursor(10 * WINDOW) })
    const seen = h.events.length
    // TM refills from under its low mark, behind its frontier.
    h.head(TM, 3_500)
    // λ's head stands one reply behind its frontier, on the last step of the reply before its newest: its lookahead is
    // that newest reply's charge, and it waits at its frontier.
    h.head(LAMBDA_KEY, WINDOW - RECORD_CHUNK)
    await h.drain()
    const after = h.events.slice(seen)
    const firstLambda = after.findIndex((e) => e.startsWith(LAMBDA_KEY))
    const lastTm = after.findLastIndex((e) => e.startsWith(TM))
    expect(after.filter((e) => e.startsWith(TM))).toEqual([
      `${TM}@0 4096..4351 null`,
      `${TM}@0 4352..4607 null`,
      `${TM}@0 4608..4608 null`,
    ])
    expect(lastTm).toBeLessThan(firstLambda)
    expect(h.steps(LAMBDA_KEY).at(-1)).toBe(WINDOW - RECORD_CHUNK + HIGH)
  })

  it('a later first fill waits behind a leg refilling from under its low mark', async () => {
    const h = await filled({ [LAMBDA_KEY]: cursor(10 * WINDOW), [TM]: cursor(10 * WINDOW) })
    const seen = h.events.length
    h.head(TM, 3_500)
    const rewound = h.rewind(LAMBDA_KEY, 1)
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    const after = h.events.slice(seen)
    const firstFill = after.findIndex((e) => e.startsWith(`${LAMBDA_KEY}@1`))
    const lastTm = after.findLastIndex((e) => e.startsWith(TM))
    expect(lastTm).toBeLessThan(firstFill)
    expect(h.steps(TM).at(-1)).toBe(3_584 + HIGH)
    expect(h.steps(LAMBDA_KEY, 1)).toEqual(range(0, WINDOW - 1))
  })

  it('a head of an older epoch is dropped', async () => {
    const h = await filled({ [TM]: cursor(10 * WINDOW) })
    const rewound = h.rewind(TM, 1)
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    const fill = h.steps(TM, 1)
    expect(fill).toEqual(range(0, WINDOW - 1))
    h.head(TM, WINDOW - 1, { playing: true }, 0)
    await h.drain()
    expect(h.steps(TM, 1)).toEqual(fill)
    expect(h.streams.mode(TM)).toBe('follow')
    // The same head at the leg's epoch refills it.
    h.head(TM, WINDOW - 1, { playing: true }, 1)
    await h.drain()
    expect(h.steps(TM, 1).at(-1)).toBe(WINDOW - 1 + HIGH)
  })
})

/**
 * **THE ENGINE PAUSES ON NO FRAME INSIDE A SETUP** (`RecordLeg.inside`). A head on the setup's first instruction waits
 * for its end, which a leg paused before it would never record, since only a head that moves lets it go on.
 */
describe('Streams, a setup larger than the high mark', () => {
  const FROM = WINDOW + 10
  const END = FROM + 3 * HIGH
  const setup = [FROM, END - 1] as const

  it('is recorded to its end for a head that waits at its start, and no further', async () => {
    const h = await filled({ [TM]: cursor(100 * WINDOW, { setup }) })
    h.head(TM, WINDOW - 1)
    await h.drain()
    expect(h.steps(TM).at(-1), 'its end').toBe(END)
    expect(h.steps(TM)).toEqual(range(1, END))
    expect(h.posts.filter((p) => p.frames.length === 0)).toEqual([])
  })

  it('is recorded to its end for a head that plays, and for a run', async () => {
    for (const over of [{ playing: true }, null]) {
      const h = await filled({ [TM]: cursor(100 * WINDOW, { setup }) })
      h.head(TM, WINDOW - 1, over ?? {})
      if (over === null) h.streams.run(GEN, TM, 0, null)
      await h.drain()
      expect(h.steps(TM).at(-1)).toBe(END)
    }
  })

  it('is recorded to its end after a first fill that closed inside it, with no head heard of', async () => {
    const h = await filled({ [TM]: cursor(100 * WINDOW, { setup: [10, 2 * WINDOW] }) })
    expect(h.streams.filling()[TM]).toBe(false)
    expect(h.results).toEqual([GEN])
    expect(h.steps(TM)).toEqual(range(1, 2 * WINDOW + 1))
  })

  it('that ends the run, or meets the cap, stops there', async () => {
    const ended = await filled({ [TM]: cursor(END - 5, { setup }) })
    ended.head(TM, WINDOW - 1)
    await ended.drain()
    expect([ended.steps(TM).at(-1), ended.dones(TM).at(-1)]).toEqual([END - 5, 'ended'])
    const capped = await filled({ [TM]: cursor(100 * WINDOW, { setup, cap: END - 5 }) })
    capped.head(TM, WINDOW - 1)
    await capped.drain()
    expect([capped.steps(TM).at(-1), capped.dones(TM).at(-1)]).toEqual([END - 5, 'capped'])
    capped.streams.continue(GEN, TM, 0)
    await capped.drain()
    expect(capped.steps(TM).at(-1), 'and goes on to its end once raised').toBe(END)
  })
})

describe('Streams, the cap', () => {
  it('`play-past-cap` raises the cap at each hit while playing and shown, posting no `done`', async () => {
    const tm = cursor(10 * WINDOW, { cap: 4_500, raise: 300 })
    const h = await filled({ [TM]: tm })
    h.head(TM, WINDOW - 1, { playing: true })
    expect(h.streams.mode(TM)).toBe('play-past-cap')
    await h.drain()
    // Hits at 4,500, 4,800 and 5,100 on the way to the high mark.
    expect(tm.raises).toBe(3)
    expect(h.steps(TM)).toEqual(range(1, WINDOW - 1 + HIGH))
    expect(h.dones(TM).every((d) => d === null)).toBe(true)
    expect(h.results).toEqual([GEN])
  })

  it('a head with `shown: false` returns the leg to `follow`, which stops at the cap', async () => {
    const tm = cursor(10 * WINDOW, { cap: 4_500, raise: 300 })
    const h = await filled({ [TM]: tm })
    h.head(TM, WINDOW - 1, { playing: true })
    await h.drain()
    expect(tm.raises).toBe(3)
    h.head(TM, WINDOW - 1 + HIGH, { playing: true, shown: false })
    expect(h.streams.mode(TM)).toBe('follow')
    await h.drain()
    expect(tm.raises).toBe(3)
    expect(h.steps(TM).at(-1)).toBe(5_400)
    expect(h.dones(TM).at(-1)).toBe('capped')
    expect(h.streams.mode(TM)).toBe('follow')
  })

  it('`continue` raises a capped leg once and returns it to `follow`', async () => {
    const tm = cursor(10 * WINDOW, { cap: 6_000 })
    const h = await filled({ [LAMBDA_KEY]: cursor(10 * WINDOW), [TM]: tm })
    h.streams.run(GEN, TM, 0, null)
    await h.pace(TM)
    expect(h.dones(TM).at(-1)).toBe('capped')
    // Any other leg is left as it is.
    h.streams.continue(GEN, LAMBDA_KEY, 0)
    expect(h.streams.mode(LAMBDA_KEY)).toBe('follow')
    h.head(TM, 6_000)
    await h.drain()
    expect(h.steps(TM).at(-1)).toBe(6_000)
    h.streams.continue(GEN, TM, 0)
    expect(h.streams.mode(TM)).toBe('follow')
    await h.drain()
    expect(tm.raises).toBe(1)
    expect(h.steps(TM)).toEqual(range(1, 6_000 + HIGH))
    expect(h.dones(TM).at(-1)).toBeNull()
    expect(h.steps(LAMBDA_KEY).at(-1)).toBe(WINDOW - 1)
  })
})

describe('Streams, run and stop', () => {
  it('a run pauses once its lookahead past the last head reaches the high mark, and records on after a head under the low mark', async () => {
    const h = await filled({ [TM]: cursor(100 * WINDOW) })
    // The page's head on the first fill's newest step, which `startRun` reports with the run.
    h.head(TM, WINDOW - 1)
    h.streams.run(GEN, TM, 0, null)
    await h.drain()
    expect(h.steps(TM).at(-1)).toBe(WINDOW - 1 + HIGH)
    expect(h.streams.mode(TM)).toBe('run')
    // Step 4,400 stands in the reply that ends at step 4,607, the low mark behind the newest: still paused.
    h.head(TM, 4_400)
    await h.drain()
    expect(h.steps(TM).at(-1)).toBe(WINDOW - 1 + HIGH)
    // Step 4,608 stands in the reply that ends at 4,863, under the low mark.
    h.head(TM, 4_608)
    await h.drain()
    expect(h.steps(TM).at(-1)).toBe(4_863 + HIGH)
    expect(h.steps(TM)).toEqual(range(1, 4_863 + HIGH))
    expect(h.streams.mode(TM)).toBe('run')
  })

  it('`run` records to the end, leaving `ended`', async () => {
    const h = await filled({ [TM]: cursor(10_000) })
    h.streams.run(GEN, TM, 0, null)
    expect(h.streams.mode(TM)).toBe('run')
    await h.pace(TM)
    expect(h.steps(TM)).toEqual(range(1, 10_000))
    expect(h.dones(TM).at(-1)).toBe('ended')
    expect(h.streams.mode(TM)).toBe('ended')
    expect(h.results).toEqual([GEN, GEN])
  })

  it('`run` stops at the cap without raising it, leaving `follow` with `capped`', async () => {
    const tm = cursor(10 * WINDOW, { cap: 6_000 })
    const h = await filled({ [TM]: tm })
    h.streams.run(GEN, TM, 0, null)
    await h.pace(TM)
    expect(tm.raises).toBe(0)
    expect(h.steps(TM)).toEqual(range(1, 6_000))
    expect(h.dones(TM).at(-1)).toBe('capped')
    expect(h.streams.mode(TM)).toBe('follow')
    expect(h.results).toEqual([GEN, GEN])
    // A run on a capped leg records nothing.
    h.streams.run(GEN, TM, 0, null)
    await h.pace(TM)
    expect(h.steps(TM).at(-1)).toBe(6_000)
    expect(tm.raises).toBe(0)
  })

  it('`run` stops at `to`', async () => {
    const h = await filled({ [TM]: cursor(10 * WINDOW) })
    h.streams.run(GEN, TM, 0, 5_000)
    await h.pace(TM)
    // The run's last chunk ends on `to`; the leg then follows the head it last heard of, to its high mark.
    expect(h.posts.map((p) => (p.frames as readonly { step: number }[]).at(-1)?.step)).toContain(5_000)
    expect(h.steps(TM)).toEqual(range(1, h.steps(TM).at(-1) ?? 0))
    // No `done` and no `result` at `to`: the run did not end, it reached a step.
    expect(h.dones(TM).every((d) => d === null)).toBe(true)
    expect(h.results).toEqual([GEN])
    expect(h.streams.mode(TM)).toBe('follow')
  })

  it('a run with a playing, shown head stops at the cap and does not raise it, and a new head raises it', async () => {
    const tm = cursor(10 * WINDOW, { cap: 6_000 })
    const h = await filled({ [TM]: tm })
    h.head(TM, WINDOW - 1, { playing: true })
    h.streams.run(GEN, TM, 0, null)
    expect(h.streams.mode(TM)).toBe('run')
    await h.pace(TM, { playing: true })
    expect(tm.raises).toBe(0)
    expect(h.steps(TM)).toEqual(range(1, 6_000))
    expect(h.dones(TM).at(-1)).toBe('capped')
    expect(h.streams.mode(TM)).toBe('follow')
    expect(h.results).toEqual([GEN, GEN])
    h.head(TM, 6_000, { playing: true })
    expect(tm.raises).toBe(1)
    expect(h.streams.mode(TM)).toBe('play-past-cap')
  })

  it('a `run` or a `stop` of another generation or epoch changes nothing', async () => {
    const h = await filled({ [TM]: cursor(100 * WINDOW) })
    h.streams.run(GEN - 1, TM, 0, null)
    h.streams.run(GEN, TM, 1, null)
    expect(h.streams.mode(TM)).toBe('follow')
    await h.drain()
    expect(h.steps(TM).at(-1)).toBe(WINDOW - 1)
    h.streams.run(GEN, TM, 0, null)
    await h.release(2)
    h.streams.stop(GEN - 1, TM, 0)
    h.streams.stop(GEN, TM, 1)
    expect(h.streams.mode(TM)).toBe('run')
    h.streams.stop(GEN, TM, 0)
    expect(h.streams.mode(TM)).toBe('follow')
  })

  it('`stop` ends a run between chunks', async () => {
    const h = await filled({ [TM]: cursor(100 * WINDOW) })
    h.head(TM, WINDOW - 1)
    h.streams.run(GEN, TM, 0, null)
    await h.release(3)
    const posted = h.posts.length
    // The run was recording past the first fill when the stop came.
    expect(h.streams.mode(TM)).toBe('run')
    expect(h.steps(TM).at(-1)).toBeGreaterThan(WINDOW - 1)
    h.streams.stop(GEN, TM, 0)
    expect(h.streams.mode(TM)).toBe('follow')
    await h.drain()
    expect(h.posts).toHaveLength(posted)
  })
})

describe('Streams, results', () => {
  it('a `result` after the first fills and at any `done`, none for `continue` alone', async () => {
    const h = await filled({ [LAMBDA_KEY]: cursor(100), [TM]: cursor(10 * WINDOW, { cap: 6_000 }) })
    // λ ended inside its first fill, and the build posted one `result`, after TM's fill.
    expect(h.dones(LAMBDA_KEY)).toEqual(['ended'])
    expect(h.results).toEqual([GEN])
    expect(h.events.at(-1)).toBe(`result ${GEN}`)
    expect(h.events.at(-2)).toBe(`${TM}@0 3841..4095 null`)
    h.streams.run(GEN, TM, 0, null)
    await h.pace(TM)
    expect(h.results).toEqual([GEN, GEN])
    h.streams.continue(GEN, TM, 0)
    await h.drain()
    expect(h.results).toEqual([GEN, GEN])
  })

  it("a run asked for while a build fills owes no `result` of its own: the build's names it", async () => {
    const h = harness({ [TM]: cursor(10 * WINDOW), [RXM]: cursor(100), [RXM_OPT]: cursor(10 * WINDOW) }, [TM])
    const built = h.build()
    const asked = [RXM, RXM_OPT].map((key) => h.streams.fresh(GEN, h.legOf(key), 0))
    for (let n = 0; h.streams.filling()[RXM] || h.streams.filling()[RXM_OPT]; n += 1) {
      expect(n, 'precondition: both fills end').toBeLessThan(100)
      await h.release()
    }
    expect(await settled(Promise.all(asked)), 'each fill over').toBe(true)
    expect(h.streams.filling()[TM], "precondition: the build's still open").toBe(true)
    expect(h.results).toEqual([])
    await h.drain()
    expect(await settled(built)).toBe(true)
    expect(h.results).toEqual([GEN])
    expect(h.events.at(-1), 'after every chunk').toBe(`result ${GEN}`)
  })

  it("the drop of a build's last run posts the `result` that names one recorded since", async () => {
    const h = harness({ [TM]: cursor(10 * WINDOW), [RXM]: cursor(100) }, [TM])
    const built = h.build()
    const asked = h.streams.fresh(GEN, h.legOf(RXM), 0)
    await h.release()
    expect(await settled(asked), 'precondition: its fill is over').toBe(true)
    expect(h.streams.filling(), "precondition: the build's is open").toEqual({ [TM]: true, [RXM]: false })
    expect(h.results).toEqual([])
    h.streams.drop(TM)
    expect(await settled(built)).toBe(true)
    expect(h.results).toEqual([GEN])
    await h.drain()
    expect(h.results, 'the one `result`').toEqual([GEN])
  })

  it("a run asked for while a build fills owes its own `result` once the build's is posted", async () => {
    const h = harness({ [RXM]: cursor(1_000), [TM]: cursor(100) }, [RXM])
    void h.build()
    void h.streams.fresh(GEN, h.legOf(TM), 0)
    await h.drain()
    expect(h.dones(TM)).toEqual(['ended'])
    expect(h.events.filter((e) => e.startsWith('result') || e.startsWith(TM))).toEqual([
      `result ${GEN}`,
      `${TM}@0 0..100 ended`,
      `result ${GEN}`,
    ])
  })

  it('the first frame after a rewind is step 0, and its fill posts no `result`', async () => {
    const tm = cursor(3 * WINDOW)
    const h = await filled({ [TM]: tm })
    const seen = h.events.length
    const rewound = h.rewind(TM, 1, () => {
      h.events.push(`hold at ${tm.at}`)
    })
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    expect(h.events.slice(seen, seen + 3)).toEqual([
      `hold at ${WINDOW - 1}`,
      `rewind ${TM} from ${WINDOW - 1}`,
      `${TM}@1 0..${RECORD_CHUNK} null`,
    ])
    expect(h.steps(TM, 1)).toEqual(range(0, WINDOW - 1))
    expect(h.epochs[TM]).toBe(1)
    expect(h.results).toEqual([GEN])
    expect(h.streams.mode(TM)).toBe('follow')
    expect(h.streams.filling()[TM]).toBe(false)
    // Epoch 0 is now stale while epoch 1 is accepted.
    h.head(TM, WINDOW - 1, {}, 0)
    await h.drain()
    expect(h.steps(TM, 1)).toEqual(range(0, WINDOW - 1))
    h.head(TM, WINDOW - 1, {}, 1)
    await h.drain()
    expect(h.steps(TM, 1).at(-1)).toBe(WINDOW - 1 + HIGH)
  })
})

describe('Streams, generations and epochs', () => {
  it('a chunk whose generation moved posts nothing', async () => {
    const h = harness({ [TM]: cursor(10 * WINDOW) })
    void h.build()
    const posted = h.posts.length
    h.live.gen = GEN + 1
    await h.drain()
    expect(h.posts).toHaveLength(posted)
    expect(h.failures).toEqual([])
  })

  it("a chunk whose leg's epoch moved posts nothing", async () => {
    const h = harness({ [TM]: cursor(10 * WINDOW) })
    void h.build()
    const posted = h.posts.length
    // A request the engine did not take raised the leg's epoch, as an `ensure-leg` raises its key's.
    h.epochs[TM] = 1
    await h.drain()
    expect(h.posts).toHaveLength(posted)
    expect(h.failures).toEqual([])
  })

  it("`fresh` records only at the leg's epoch, which the host's raise sets", async () => {
    const h = await filled({ [CLIF]: cursor(10 * WINDOW) })
    expect(h.results).toEqual([GEN])
    const clif = h.legOf(CLIF)
    // What an `ensure-leg` does to the worker's record before it builds the stepper.
    h.epochs[CLIF] = 2
    await h.streams.fresh(GEN, clif, 1)
    await h.drain()
    expect(h.posts).toEqual([])
    const fresh = h.streams.fresh(GEN, clif, 2)
    await h.drain()
    expect(await settled(fresh)).toBe(true)
    expect(h.steps(CLIF, 2)).toEqual(range(0, WINDOW - 1))
    expect(h.results).toEqual([GEN, GEN])
  })

  it('a rewind to no newer epoch records nothing', async () => {
    const h = await filled({ [TM]: cursor(10 * WINDOW) })
    const rewound = h.rewind(TM, 1)
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    const posted = h.posts.length
    let held = false
    await h.streams.rewind(GEN, TM, 1, () => {
      held = true
    })
    await h.drain()
    expect(held).toBe(false)
    expect(h.posts).toHaveLength(posted)
  })
})

describe('Streams, the λ memory limit', () => {
  it("memory over the limit and past the mark ends λ with `memory-limit` in that chunk's reply", async () => {
    const h = harness({ [LAMBDA_KEY]: cursor(10 * WINDOW) })
    void h.build()
    h.memory.bytes = LAMBDA_MEMORY_LIMIT + 1
    await h.drain()
    expect(h.events.slice(1)).toEqual([
      `${LAMBDA_KEY}@0 1..${RECORD_CHUNK} null`,
      `${LAMBDA_KEY}@0 ${RECORD_CHUNK + 1}..${2 * RECORD_CHUNK} memory-limit`,
      `result ${GEN}`,
    ])
    expect(h.streams.mode(LAMBDA_KEY)).toBe('ended')
  })

  it('memory over the limit at the mark records on, so a rewound leg records again', async () => {
    const h = harness({ [LAMBDA_KEY]: cursor(10 * WINDOW) })
    h.memory.bytes = LAMBDA_MEMORY_LIMIT + MIB
    void h.build()
    await h.drain()
    expect(h.steps(LAMBDA_KEY)).toEqual(range(1, WINDOW - 1))
    expect(h.dones(LAMBDA_KEY).every((d) => d === null)).toBe(true)
    h.memory.bytes = LAMBDA_MEMORY_LIMIT + 2 * MIB
    h.head(LAMBDA_KEY, WINDOW - 1)
    await h.drain()
    expect(h.dones(LAMBDA_KEY).at(-1)).toBe('memory-limit')
    const rewound = h.rewind(LAMBDA_KEY, 1)
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    expect(h.steps(LAMBDA_KEY, 1)).toEqual(range(0, WINDOW - 1))
    expect(h.posts.filter((p) => p.epoch === 1).every((p) => p.done === null)).toBe(true)
  })
})

/**
 * The λ leg forgets the checkpoints below the oldest step the page's ring keeps (spec §5.5, call 26): after each chunk,
 * below the latest head's `oldest` under the leg's epoch, and below step 0 before any.
 */
describe('Streams, forgetting below the oldest step', () => {
  const lambdaPosts = (h: ReturnType<typeof harness>, epoch: number) =>
    h.posts.filter((p) => p.key === LAMBDA_KEY && p.epoch === epoch)

  it("after each λ chunk the leg forgets below its head's oldest step, not its step", async () => {
    const h = await filled({ [LAMBDA_KEY]: cursor(10 * WINDOW) })
    expect(
      h.forgets.map((f) => f.step),
      'before any head, below step 0',
    ).toEqual(lambdaPosts(h, 0).map(() => 0))
    const mark = h.forgets.length
    const from = h.posts.length
    h.head(LAMBDA_KEY, WINDOW - 1, { oldest: 1_000 })
    await h.drain()
    const after = h.posts.slice(from)
    expect(after.length, 'precondition: the head brought λ chunks').toBeGreaterThan(0)
    // EVERY CHUNK FORGETS, BEFORE THE NEXT ONE RECORDS (spec §5.5, call 26): checkpoints are most of what a long λ run
    // holds, and those below a floor that moved wait on no later chunk to go.
    expect(h.forgets.slice(mark)).toEqual(after.map((_, i) => ({ step: 1_000, posted: from + i + 1 })))
  })

  /** **A HEAD DURING A RUN MOVES THE FLOOR TOO**: `⏭` records on with no pause, unseen or not, and makes checkpoints. */
  it("a head during a run moves the floor for the run's chunks", async () => {
    const h = await filled({ [LAMBDA_KEY]: cursor(10 * WINDOW) })
    h.streams.run(GEN, LAMBDA_KEY, 0, null)
    expect(h.streams.mode(LAMBDA_KEY), 'precondition: ⏭ runs').toBe('run')
    const mark = h.forgets.length
    const from = h.posts.length
    h.head(LAMBDA_KEY, WINDOW - 1, { oldest: 1_000 })
    await h.drain()
    const after = h.posts.slice(from)
    expect(after.length, 'precondition: the run brought λ chunks').toBeGreaterThan(0)
    expect(h.forgets.slice(mark).map((f) => f.step)).toEqual(after.map(() => 1_000))
  })

  it('a head of an older epoch moves no floor', async () => {
    const h = await filled({ [LAMBDA_KEY]: cursor(10 * WINDOW) })
    h.head(LAMBDA_KEY, WINDOW - 1, { oldest: 1_000 })
    await h.drain()
    expect(h.forgets.at(-1)?.step, 'precondition: the head moved the floor').toBe(1_000)
    const mark = h.forgets.length
    const rewound = h.rewind(LAMBDA_KEY, 1)
    h.head(LAMBDA_KEY, WINDOW - 1, { oldest: 2_000 }, 0)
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
    const h = await filled({ [RXM]: cursor(10, { faults: true }) })
    expect(h.events).toContain(`${RXM}@0 1..10 ended`)
    expect(h.endFrames(RXM)).toEqual([[10, null]])
    expect(h.ring(RXM)).toEqual(ended(10))
  })

  it('after a first fill that closed at its window', async () => {
    const h = await filled({ [RXM]: cursor(WINDOW - 1, { faults: true }) })
    expect(h.dones(RXM).at(-1)).toBeNull()
    h.head(RXM, WINDOW - 1)
    await h.drain()
    expect(h.events.at(-2)).toBe(`${RXM}@0 - ended`)
    expect(h.endFrames(RXM).at(-1)).toEqual([WINDOW - 1, null])
    expect(h.ring(RXM)).toEqual(ended(WINDOW - 1))
  })

  it('after a chunk that closed at the high mark', async () => {
    const h = await filled({ [RXM]: cursor(WINDOW - 1 + HIGH, { faults: true }) })
    h.head(RXM, WINDOW - 1)
    await h.drain()
    expect(h.steps(RXM).at(-1)).toBe(WINDOW - 1 + HIGH)
    expect(h.dones(RXM).at(-1), 'paused at the high mark, its end not yet met').toBeNull()
    h.head(RXM, WINDOW - 1 + HIGH)
    await h.drain()
    expect(h.events.at(-2)).toBe(`${RXM}@0 - ended`)
    expect(h.ring(RXM)).toEqual(ended(WINDOW - 1 + HIGH))
  })

  it('after a chunk that closed at `RECORD_CHUNK` steps', async () => {
    const h = await filled({ [RXM]: cursor(WINDOW - 1 + RECORD_CHUNK, { faults: true }) })
    h.head(RXM, WINDOW - 1)
    await h.drain()
    const last = WINDOW - 1 + RECORD_CHUNK
    expect(h.events.slice(-3, -1)).toEqual([`${RXM}@0 ${WINDOW}..${last} null`, `${RXM}@0 - ended`])
    expect(h.ring(RXM)).toEqual(ended(last))
  })

  it('right after step 0, in `compiled`’s frame’s place', async () => {
    const h = await filled({ [RXM]: cursor(0, { faults: true }) })
    expect(h.events).toContain(`${RXM}@0 - ended`)
    expect(h.endFrames(RXM)).toEqual([[0, null]])
    expect(h.ring(RXM)).toEqual([[0, null]])
  })

  it('after a rewind, in the place of the frame its own chunk opened with', async () => {
    const h = await filled({ [RXM]: cursor(0, { faults: true }) })
    await h.rewind(RXM, 1)
    await h.drain()
    expect(h.posts.filter((p) => p.epoch === 1).map((p) => [p.frames, p.endFrame])).toEqual([
      [[{ step: 0, next: 0 }], { step: 0, next: null }],
    ])
  })

  it('none for a step cap, which a raise resumes, nor for a leg that reads no end frame', async () => {
    const h = await filled({ [RXM]: cursor(100, { cap: 5, faults: true }), [TM]: cursor(10) })
    expect(h.dones(RXM)).toEqual(['capped'])
    expect(h.endFrames(RXM)).toEqual([null])
    expect(h.ring(RXM).at(-1)).toEqual([5, 5])
    expect(h.dones(TM)).toEqual(['ended'])
    expect(h.endFrames(TM)).toEqual([null])
  })
})

describe('Streams, keyed multi-leg', () => {
  it('streams_two_legs_of_the_same_kind_independently', async () => {
    const rxm0 = cursor(10 * WINDOW, { cap: 5_000 })
    const rxmOpt = cursor(10 * WINDOW, { finish: 'heap-full', cap: 10 * WINDOW })
    const tmUnary = cursor(50)
    const tmBinary = cursor(120, { finish: 'depth-refused' })
    const h = await filled({ [RXM]: rxm0, [RXM_OPT]: rxmOpt, [TM]: tmUnary, [TM_BIN]: tmBinary }, [
      RXM,
      RXM_OPT,
      TM,
      TM_BIN,
    ])

    expect(h.posts.every((p) => p.leg === legOfKey(p.key))).toBe(true)
    expect(h.dones(TM)).toEqual(['ended'])
    expect(h.dones(TM_BIN)).toEqual(['depth-refused'])
    expect(h.steps(TM)).toEqual(range(1, 50))
    expect(h.steps(TM_BIN)).toEqual(range(1, 120))
    expect(h.steps(RXM)).toEqual(range(1, WINDOW - 1))
    expect(h.steps(RXM_OPT)).toEqual(range(1, WINDOW - 1))

    // Each pauses at its own lookahead, which its own head alone moves.
    h.head(RXM, 3_500)
    await h.drain()
    expect(h.steps(RXM).at(-1)).toBe(3_584 + HIGH)
    expect(h.steps(RXM_OPT).at(-1)).toBe(WINDOW - 1)
    h.head(RXM_OPT, 3_800)
    await h.drain()
    expect(h.steps(RXM_OPT).at(-1)).toBe(3_840 + HIGH)
    expect(h.steps(RXM).at(-1)).toBe(3_584 + HIGH)

    // `run`, `stop`, `continue`, and `rewind` on `rxm:0` never affect `rxm:1f`.
    const optBefore = h.posts.filter((p) => p.key === RXM_OPT)
    h.streams.run(GEN, RXM, 0, null)
    expect(h.streams.mode(RXM)).toBe('run')
    expect(h.streams.mode(RXM_OPT)).toBe('follow')
    await h.release(1)
    h.streams.stop(GEN, RXM, 0)
    expect(h.streams.mode(RXM)).toBe('follow')
    await h.drain()

    h.streams.run(GEN, RXM, 0, null)
    await h.pace(RXM)
    expect(h.dones(RXM).at(-1)).toBe('capped')
    expect(h.streams.mode(RXM_OPT)).toBe('follow')
    h.streams.continue(GEN, RXM, 0)
    expect(rxm0.raises).toBe(1)
    expect(rxmOpt.raises).toBe(0)
    await h.drain()

    const rewound = h.rewind(RXM, 1)
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    expect(h.steps(RXM, 1)).toEqual(range(0, WINDOW - 1))
    expect(h.posts.filter((p) => p.key === RXM_OPT)).toEqual(optBefore)

    // And `rxm:1f` runs to its own end, which leaves `rxm:0` where it was.
    const zeroBefore = h.posts.filter((p) => p.key === RXM)
    h.streams.run(GEN, RXM_OPT, 0, null)
    await h.pace(RXM_OPT)
    expect(h.dones(RXM_OPT).at(-1)).toBe('heap-full')
    expect(h.steps(RXM_OPT)).toEqual(range(1, 10 * WINDOW))
    expect(h.streams.mode(RXM_OPT)).toBe('ended')
    expect(h.streams.mode(RXM)).toBe('follow')
    expect(h.posts.filter((p) => p.key === RXM)).toEqual(zeroBefore)
  })

  it('drop_removes_one_key_and_unblocks_fill_completion', async () => {
    const h = harness({ [RXM_OPT]: cursor(10 * WINDOW), [RXM]: cursor(200) }, [RXM_OPT, RXM])
    const built = h.build()
    expect(h.steps(RXM_OPT)).toEqual(range(1, RECORD_CHUNK))
    expect(h.steps(RXM)).toEqual([])
    expect(h.streams.filling()[RXM_OPT]).toBe(true)
    expect(await settled(built)).toBe(false)

    h.streams.drop(RXM_OPT)
    expect(h.streams.filling()[RXM_OPT]).toBeUndefined()
    expect(h.streams.mode(RXM_OPT)).toBe('ended')
    await h.drain()
    expect(await settled(built)).toBe(true)
    expect(h.steps(RXM)).toEqual(range(1, 200))
    expect(h.steps(RXM_OPT)).toEqual(range(1, RECORD_CHUNK))
    expect(h.results).toEqual([GEN])
  })

  it('drop_of_the_last_key_still_filling_ends_the_fill_with_its_result', async () => {
    const h = harness({ [RXM]: cursor(100), [RXM_OPT]: cursor(10 * WINDOW) }, [RXM, RXM_OPT])
    const built = h.build()
    await h.release(1)
    expect(h.streams.filling(), 'precondition: one key still fills').toEqual({ [RXM]: false, [RXM_OPT]: true })
    expect(await settled(built)).toBe(false)
    expect(h.results).toEqual([])

    const posted = h.posts.length
    h.streams.drop(RXM_OPT)
    expect(await settled(built), 'the fill over at the drop, with no chunk after it').toBe(true)
    expect(h.results).toEqual([GEN])
    await h.drain()
    expect(h.posts).toHaveLength(posted)
    expect(h.results, 'the one `result`').toEqual([GEN])
  })

  /**
   * **THE ENGINE ENDS A THROWING KEY'S FILL AS FAILED BEFORE IT TELLS THE HOST**, so a host that drops the key as it
   * hears, here without `failed`, does not end the fill as a clean one. The worker's own drops of a clif or asm leg
   * that threw say `failed` too, since a throw outside the engine's chunks drops one still filling.
   */
  it('drop_called_from_failed_ends_the_fill_and_owes_no_result', async () => {
    const h = harness({ [RXM]: cursor(100), [RXM_OPT]: cursor(10 * WINDOW, { throwAt: 300 }) }, [RXM, RXM_OPT])
    h.hooks.failed = (key) => h.streams.drop(key)
    const built = h.build()
    await h.drain()
    expect(h.failures.map(([key]) => key)).toEqual([RXM_OPT])
    expect(await settled(built)).toBe(true)
    expect(h.streams.filling()).toEqual({ [RXM]: false })
    expect(h.steps(RXM)).toEqual(range(1, 100))
    expect(h.results).toEqual([])
  })

  it('pick_prioritizes_kinds_in_LEGS_order_across_multiple_keys', async () => {
    // Pass TM keys before RXM keys so ordering proves the kinds' place in `LEGS` takes precedence over input order.
    const h = harness({ [TM]: cursor(100), [TM_BIN]: cursor(100), [RXM]: cursor(100), [RXM_OPT]: cursor(100) }, [
      TM,
      TM_BIN,
      RXM,
      RXM_OPT,
    ])
    const built = h.build()
    await h.drain()
    expect(await settled(built)).toBe(true)
    const order = h.posts.map((p) => p.key)
    expect(order).toEqual([RXM, RXM_OPT, TM, TM_BIN])
  })

  it('rewind_superseding_fresh_fill_posts_no_result', async () => {
    const clif = cursor(10 * WINDOW)
    const h = await filled({ [CLIF]: clif })
    const fresh = h.streams.fresh(GEN, h.legOf(CLIF), 0)
    expect(h.streams.filling()[CLIF]).toBe(true)
    expect(await settled(fresh)).toBe(false)

    // Even before draining, `hold()` mirrors the epoch and supersedes `fresh` with no spurious `result`.
    const rewound = h.rewind(CLIF, 1, () => {
      h.events.push(`hold at ${clif.at}`)
    })
    expect(h.epochs[CLIF]).toBe(1)
    expect(await settled(fresh)).toBe(true)
    expect(h.results).toEqual([GEN])
    expect(h.events.indexOf(`hold at ${RECORD_CHUNK}`)).toBeLessThan(
      h.events.indexOf(`rewind ${CLIF} from ${RECORD_CHUNK}`),
    )
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    expect(h.steps(CLIF, 1)).toEqual(range(0, WINDOW - 1))
    expect(h.results).toEqual([GEN])
  })

  it('rewind_superseding_fresh_fill_without_host_mirror_posts_no_result', async () => {
    const h = await filled({ [CLIF]: cursor(10 * WINDOW) })
    const fresh = h.streams.fresh(GEN, h.legOf(CLIF), 0)
    expect(h.streams.filling()[CLIF]).toBe(true)

    const rewound = h.streams.rewind(GEN, CLIF, 1, () => {})
    expect(await settled(fresh)).toBe(true)
    expect(h.results).toEqual([GEN])
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    expect(h.results).toEqual([GEN])
  })

  it('drop_with_failed_does_not_call_result', async () => {
    // Single-key `fresh` fill (the `stepperThrew` path inside `postResult`).
    const h1 = await filled({ [CLIF]: cursor(10 * WINDOW) })
    const fresh = h1.streams.fresh(GEN, h1.legOf(CLIF), 0)
    h1.streams.drop(CLIF, { failed: true })
    expect(h1.streams.filling()[CLIF]).toBeUndefined()
    expect(h1.streams.mode(CLIF)).toBe('ended')
    expect(await settled(fresh)).toBe(true)
    expect(h1.results).toEqual([GEN])

    // Multi-key `build` fill: remaining key finishes, fill settles, and no `result` is called.
    const h2 = harness({ [RXM_OPT]: cursor(10 * WINDOW), [RXM]: cursor(200) }, [RXM_OPT, RXM])
    const built = h2.build()
    h2.streams.drop(RXM_OPT, { failed: true })
    await h2.drain()
    expect(await settled(built)).toBe(true)
    expect(h2.steps(RXM)).toEqual(range(1, 200))
    expect(h2.steps(RXM_OPT)).toEqual(range(1, RECORD_CHUNK))
    expect(h2.results).toEqual([])
  })

  it('external_epoch_bump_supersedes_rewound_stream', async () => {
    const h = await filled({ [TM]: cursor(10 * WINDOW) })
    const rewound = h.rewind(TM, 1)
    expect(h.epochs[TM]).toBe(1)
    const posted = h.posts.length
    h.epochs[TM] = 2
    h.head(TM, 0, { playing: true }, 1)
    await h.drain()
    expect(await settled(rewound)).toBe(true)
    expect(h.posts).toHaveLength(posted)
    expect(h.streams.mode(TM)).toBe('ended')
  })
})

/**
 * **A VIEW KEEPS ITS OLD RUN UNTIL THE NEW ONE HAS FRAMES** (`view-legs.ts`), so a switch gives a kind two runs at
 * once, and the one asked for last is the one a person waits for. `CLIF` is the old run here, `CLIF_OPT` the new one.
 */
describe('Streams, the order within a kind', () => {
  type Harness = ReturnType<typeof harness>
  const FILL = WINDOW / RECORD_CHUNK
  const long = (over: Partial<Cursor> = {}) => cursor(10 * WINDOW, over)
  /** Record `key` as a request of its own does. */
  const ask = (h: Harness, key: LegKey) => void h.streams.fresh(GEN, h.legOf(key), 0)
  /** Ask for `key` as an rxm or TM request does, whose step 0 is announced. */
  const askAnnounced = (h: Harness, key: LegKey) => void h.streams.fresh(GEN, h.legOf(key), 0, () => {})
  /** The chunks from post `from` on: each key in turn, with how many it had in a row. */
  const turns = (h: Harness, from: number): [LegKey, number][] => {
    const out: [LegKey, number][] = []
    for (const { key } of h.posts.slice(from)) {
      const last = out.at(-1)
      if (last?.[0] === key) last[1] += 1
      else out.push([key, 1])
    }
    return out
  }
  /** A TM run that is over, and the old run asked for. */
  const switching = async (over: Partial<Cursor> = {}): Promise<Harness> => {
    const h = await filled({ [TM]: cursor(10), [CLIF]: long(over), [CLIF_OPT]: long() }, [TM])
    ask(h, CLIF)
    return h
  }

  it.each<[what: string, over: Partial<Cursor>, put: (h: Harness) => Promise<void>, more: boolean]>([
    ['fills', {}, (h) => h.release(2), true],
    [
      'fills, ⏭ pressed in it',
      {},
      async (h) => {
        await h.release(2)
        h.streams.run(GEN, CLIF, 0, null)
      },
      true,
    ],
    [
      'refills as it plays',
      {},
      async (h) => {
        await h.drain()
        h.head(CLIF, 3_500, { playing: true })
      },
      true,
    ],
    [
      'refills at rest',
      {},
      async (h) => {
        await h.drain()
        h.head(CLIF, 3_500)
      },
      true,
    ],
    [
      'is run on by ⏭',
      {},
      async (h) => {
        await h.drain()
        h.head(CLIF, WINDOW - 1)
        h.streams.run(GEN, CLIF, 0, null)
      },
      true,
    ],
    [
      'plays past its cap',
      { cap: 4_000 },
      async (h) => {
        await h.drain()
        h.head(CLIF, 3_500, { playing: true })
      },
      true,
    ],
    ['stands at its cap', { cap: 4_000 }, (h) => h.drain(), false],
  ])('a run asked for has the next chunk while the old one %s', async (_, over, put, more) => {
    const h = await switching(over)
    await put(h)
    const from = h.posts.length
    ask(h, CLIF_OPT)
    await h.drain()
    const after = turns(h, from).map(([key]) => key)
    expect(after.includes(CLIF), 'precondition: whether the old run had a chunk to come').toBe(more)
    expect(after[0]).toBe(CLIF_OPT)
    expect(h.steps(CLIF_OPT)).toEqual(range(0, WINDOW - 1))
  })

  it('a refill goes on after that one chunk, before the rest of the first fill', async () => {
    const h = await switching()
    await h.drain()
    h.head(CLIF, 3_500, { playing: true })
    const from = h.posts.length
    ask(h, CLIF_OPT)
    await h.drain()
    expect(turns(h, from)).toEqual([
      [CLIF_OPT, 1],
      [CLIF, 2],
      [CLIF_OPT, FILL - 1],
    ])
  })

  it('the first fill asked for last is recorded whole before the rest of an older one', async () => {
    const h = await switching()
    await h.release(2)
    const [from, heard] = [h.posts.length, h.events.length]
    ask(h, CLIF_OPT)
    await h.drain()
    expect(turns(h, from)).toEqual([
      [CLIF_OPT, FILL],
      [CLIF, FILL - 3],
    ])
    const chunks = (key: LegKey, count: number) => Array.from({ length: count }, () => key)
    expect(
      h.events.slice(heard).map((e) => e.split(/[@ ]/)[0]),
      "each run's `result` as its own fill ends",
    ).toEqual([...chunks(CLIF_OPT, FILL), 'result', ...chunks(CLIF, FILL - 3), 'result'])
  })

  const PLAYS: Partial<HeadAt> = { playing: true }
  it.each<[what: string, heads: readonly [LegKey, Partial<HeadAt>][], turns: [LegKey, number][]]>([
    [
      'plays is recorded whole before the rest of one asked for since',
      [[CLIF, PLAYS]],
      [
        [CLIF, FILL - 3],
        [CLIF_OPT, FILL - 1],
      ],
    ],
    [
      'plays with no view on it waits for the one asked for since',
      [[CLIF, { playing: true, shown: false }]],
      [
        [CLIF_OPT, FILL - 1],
        [CLIF, FILL - 3],
      ],
    ],
    [
      'plays beside one asked for since that plays too waits for it',
      [
        [CLIF, PLAYS],
        [CLIF_OPT, PLAYS],
      ],
      [
        [CLIF_OPT, FILL - 1],
        [CLIF, FILL - 3],
      ],
    ],
  ])('of two first fills under way, one that %s', async (_, heads, expected) => {
    const h = await switching()
    await h.release(2)
    ask(h, CLIF_OPT)
    await h.release()
    expect(turns(h, 1), 'precondition: each has had a turn').toEqual([
      [CLIF, 3],
      [CLIF_OPT, 1],
    ])
    const from = h.posts.length
    for (const [key, over] of heads) h.head(key, 100, over)
    await h.drain()
    expect(turns(h, from)).toEqual(expected)
  })

  it('a run asked for has its first chunk before one that plays in its first fill, which goes on until it is paused', async () => {
    const h = await switching()
    await h.release(2)
    h.head(CLIF, 100, PLAYS)
    const from = h.posts.length
    ask(h, CLIF_OPT)
    await h.release(3)
    h.head(CLIF, 200)
    await h.drain()
    expect(turns(h, from)).toEqual([
      [CLIF_OPT, 1],
      [CLIF, 2],
      [CLIF_OPT, FILL - 1],
      [CLIF, FILL - 5],
    ])
  })

  /** Its books keep their place in the engine's table, so the order cannot be read off that. */
  it('a rewind counts as asking for the run again', async () => {
    const h = await switching()
    ask(h, CLIF_OPT)
    const from = h.posts.length
    void h.rewind(CLIF, 1)
    await h.drain()
    expect(turns(h, from)).toEqual([
      [CLIF, 1],
      [CLIF_OPT, 1],
      [CLIF, FILL - 1],
      [CLIF_OPT, FILL - 1],
    ])
  })

  it('a run asked for takes a turn of its own kind, and none of another that refills', async () => {
    const h = await filled({ [TM]: long(), [CLIF]: long(), [CLIF_OPT]: long() }, [TM])
    ask(h, CLIF)
    await h.drain()
    h.head(CLIF, 3_500, { playing: true })
    h.head(TM, 3_500, { playing: true })
    const from = h.posts.length
    ask(h, CLIF_OPT)
    await h.drain()
    expect(turns(h, from)).toEqual([
      [TM, 1],
      [CLIF_OPT, 1],
      [CLIF, 1],
      [TM, 1],
      [CLIF, 1],
      [TM, 1],
      [CLIF_OPT, FILL - 1],
    ])
  })

  it('with one run of each kind the order is that of the groups and the kinds', async () => {
    const h = await filled({ [LAMBDA_KEY]: long(), [RXM]: long(), [TM]: long(), [CLIF]: long() }, [LAMBDA_KEY, RXM, TM])
    h.head(TM, 3_500, { playing: true })
    h.head(LAMBDA_KEY, WINDOW - 1)
    const from = h.posts.length
    void h.rewind(RXM, 1)
    ask(h, CLIF)
    await h.drain()
    expect(turns(h, from)).toEqual([
      [TM, 2],
      [RXM, FILL],
      [CLIF, FILL],
      [LAMBDA_KEY, HIGH / RECORD_CHUNK],
    ])
  })

  it('of two asked for with no turn yet, the last has its first chunk first, though the other plays', async () => {
    const h = harness({ [LAMBDA_KEY]: long(), [RXM]: long(), [RXM_OPT]: long() }, [LAMBDA_KEY])
    void h.build()
    askAnnounced(h, RXM)
    h.head(RXM, 0, PLAYS)
    askAnnounced(h, RXM_OPT)
    await h.drain()
    expect(turns(h, 0)).toEqual([
      [LAMBDA_KEY, FILL],
      [RXM_OPT, 1],
      [RXM, FILL],
      [RXM_OPT, FILL - 1],
    ])
  })

  /** The clif and asm runs of a compile come after its `build`, each as its stepper is ready. */
  describe("a compile's runs", () => {
    const SINCE = 'clif:7ff:speed'
    const record = (h: Harness, key: LegKey) =>
      void h.streams.fresh(GEN, h.legOf(key), 0, undefined, { compiled: true })
    const compiled = async (...keys: readonly LegKey[]): Promise<Harness> => {
      const cursors = { [RXM]: long(), [RXM_OPT]: long(), [CLIF]: long(), [CLIF_OPT]: long(), [SINCE]: long() }
      const h = await filled(cursors, [RXM, RXM_OPT])
      for (const key of keys) record(h, key)
      return h
    }

    it('are each recorded whole, in the order it asked for them, one that plays before its first turn too', async () => {
      const h = await compiled(CLIF, CLIF_OPT)
      h.head(CLIF_OPT, 0, PLAYS)
      await h.drain()
      expect(turns(h, 0)).toEqual([RXM, RXM_OPT, CLIF, CLIF_OPT].map((key) => [key, FILL]))
    })

    it('with no chunk yet has its first before the rest of one asked for since', async () => {
      const h = await compiled(CLIF, CLIF_OPT)
      const from = h.posts.length
      ask(h, SINCE)
      await h.drain()
      expect(turns(h, from)).toEqual([
        [SINCE, 1],
        [CLIF_OPT, 1],
        [SINCE, FILL - 1],
        [CLIF, FILL - 1],
        [CLIF_OPT, FILL - 1],
      ])
    })

    it('with no chunk yet has its first before a refill goes on, once one is asked for since', async () => {
      const h = await compiled(CLIF)
      await h.drain()
      h.head(CLIF, 3_500, PLAYS)
      const from = h.posts.length
      ask(h, SINCE)
      record(h, CLIF_OPT)
      await h.drain()
      expect(turns(h, from)).toEqual([
        [SINCE, 1],
        [CLIF_OPT, 1],
        [CLIF, 2],
        [SINCE, FILL - 1],
        [CLIF_OPT, FILL - 1],
      ])
    })

    it('whose stepper is ready only as one asked for since fills has its first chunk next', async () => {
      const h = await compiled()
      ask(h, SINCE)
      await h.release(2)
      const from = h.posts.length
      record(h, CLIF)
      await h.drain()
      expect(turns(h, from)).toEqual([
        [CLIF, 1],
        [SINCE, FILL - 3],
        [CLIF, FILL - 1],
      ])
    })

    const SINCE_RXM = 'rxm:7ff'

    it.each<[what: string, since: readonly LegKey[], turns: [LegKey, number][]]>([
      [
        'goes before the rest of one asked for since',
        [SINCE_RXM],
        [
          [SINCE_RXM, 1],
          [RXM_OPT, FILL],
          [SINCE_RXM, FILL - 1],
          [RXM, FILL],
        ],
      ],
      [
        'waits for those ahead of it with none asked for since',
        [],
        [
          [RXM, FILL],
          [RXM_OPT, FILL],
        ],
      ],
    ])('one of them that plays from the step 0 `build` announced %s', async (_, since, expected) => {
      const cursors = { [LAMBDA_KEY]: long(), [RXM]: long(), [RXM_OPT]: long(), [SINCE_RXM]: long() }
      const h = harness(cursors, [LAMBDA_KEY, RXM, RXM_OPT])
      void h.build()
      h.head(RXM_OPT, 0, PLAYS)
      for (const key of since) askAnnounced(h, key)
      await h.drain()
      expect(turns(h, 0)).toEqual([[LAMBDA_KEY, FILL], ...expected])
    })

    /** Their views have step 0 from `compiled`, so none of them shows the program before. */
    it('that `build` announced wait for all of one asked for since', async () => {
      const h = harness({ [RXM]: long(), [RXM_OPT]: long(), [SINCE_RXM]: long() }, [RXM, RXM_OPT])
      void h.build()
      ask(h, SINCE_RXM)
      await h.drain()
      expect(turns(h, 0)).toEqual([
        [RXM, 1],
        [SINCE_RXM, FILL],
        [RXM, FILL - 1],
        [RXM_OPT, FILL],
      ])
    })
  })
})
