import { describe, expect, it } from 'vitest'
import { EAGER_LEGS } from '../../src/legs'
import {
  type EagerLeg,
  EXTEND_STEPS,
  type FramesReply,
  HISTORY_BYTES,
  LEG_FRAME_BYTES,
  type Leg,
  type LegFrame,
  LOOKAHEAD_HIGH,
  RECORD_CHUNK,
  type RecordEnd,
  type RunReply,
  type RunRequest,
} from '../../src/protocol'
import type { LambdaState } from '../../src/types'
import { STEP_CAP } from './capped-steps'
import { chargedOf, fillEndIn, LONG_SRC, paceRuns } from './harness'
import { until } from './until'

/** The step-0 frame of `leg` that the `compiled` reply among `replies` carried, as a list of none or one. */
function builtFirst<K extends EagerLeg>(replies: readonly RunReply[], leg: K): LegFrame[K][] {
  const built = replies.find((r) => r.kind === 'compiled')
  const first = built?.kind === 'compiled' ? built.first[leg] : null
  return first === null ? [] : [first]
}

/** Every frame of `leg` a build's replies carried: its step 0 on its build reply, then its chunks'. */
function builtFrames<K extends EagerLeg>(replies: readonly RunReply[], leg: K): LegFrame[K][] {
  const chunked = replies.flatMap((r) => (r.kind === 'frames' && r.leg === leg ? (r.frames as LegFrame[K][]) : []))
  return [...builtFirst(replies, leg), ...chunked]
}

/**
 * Post `req` to a fresh worker and collect every reply until `last` says the answer is complete, or the worker reports
 * an error, which ends every answer.
 */
function askUntil(
  req: RunRequest,
  last: (r: RunReply) => boolean,
  timeoutMs = 30_000,
): Promise<{ replies: RunReply[]; worker: Worker }> {
  const worker = new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' })
  return new Promise((resolve, reject) => {
    const replies: RunReply[] = []
    const timer = setTimeout(() => {
      worker.terminate()
      reject(new Error(`the worker did not finish in time; got ${replies.map((r) => r.kind).join(', ')}`))
    }, timeoutMs)
    worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
      replies.push(e.data)
      if (last(e.data) || e.data.kind === 'worker-error') {
        clearTimeout(timer)
        resolve({ replies, worker })
      }
    })
    worker.postMessage(req)
  })
}

/**
 * Collect EVERY reply for one request. The worker answers many times per request, and a helper that resolved on the
 * first message would silently test only the `compiled` reply. A program's answer ends at its `result`, or at
 * `no-session` for one that did not build.
 */
function askAll(req: RunRequest, timeoutMs = 30_000): Promise<{ replies: RunReply[]; worker: Worker }> {
  return askUntil(req, (r) => r.kind === 'result' || r.kind === 'no-session', timeoutMs)
}

/**
 * A reply's generation; `null` for a `clif-load`, which speaks of the package the worker holds rather than of a run.
 */
const genOf = (r: RunReply): number | null => ('gen' in r ? r.gen : null)

const compile = (src: string, gen = 1, encoding = 'unary'): RunRequest => ({
  kind: 'compile',
  gen,
  src,
  encoding,
  clif: null,
  asm: null,
})

describe('session-worker', () => {
  it('sends the program’s rxm listing on compiled, and null with no rxm leg', async () => {
    const { replies, worker } = await askAll(compile('let x = 40; x + 2'))
    worker.terminate()
    const compiled = replies.find((r) => r.kind === 'compiled')
    expect(compiled?.kind === 'compiled' && compiled.programs.rxm).toEqual({
      program: { listing: ['li\tr0, #40', 'mov\tr1, r0', 'li\tr2, #2', 'add\trr, r1, r2', 'halt'], labels: [] },
    })

    const list = `[${Array.from({ length: 2048 }, (_, i) => i).join(', ')}]`
    const declined = await askAll(compile(list))
    declined.worker.terminate()
    const second = declined.replies.find((r) => r.kind === 'compiled')
    expect(second?.kind === 'compiled' && [second.statuses.rxm.available, second.programs.rxm]).toEqual([false, null])
  })

  /**
   * **ONLY A LEG THAT IS THERE IS ASKED**: each method throws for a declined leg, which would drop the session.
   * `EXAMPLE`'s TM run stops at compile's cap and its rxm run halts, and `let x = 40; x + 2`'s TM run halts short of
   * it; `let x = 200; x + 1` declines the TM leg, and a list of 2,048 items the rxm leg.
   */
  it('says on compiled whether compile stopped the TM and rxm runs at a cap, and false for a leg not there', async () => {
    const built = async (src: string, encoding = 'unary') => {
      const { replies, worker } = await askUntil(compile(src, 1, encoding), (r) => r.kind === 'compiled')
      worker.terminate()
      const reply = replies.at(-1)
      if (reply?.kind !== 'compiled') throw new Error(`the build ended in ${reply?.kind}, not compiled`)
      return reply
    }

    const example = await built(EXAMPLE, 'binary')
    expect({ tm: example.statuses.tm.available, rxm: example.statuses.rxm.available }, 'precondition').toEqual({
      tm: true,
      rxm: true,
    })
    expect(example.capped).toEqual({ tm: true, rxm: false })
    const uncapped = await built('let x = 40; x + 2')
    expect({ available: uncapped.statuses.tm.available, capped: uncapped.capped.tm }).toEqual({
      available: true,
      capped: false,
    })
    const noTm = await built('let x = 200; x + 1')
    expect({ available: noTm.statuses.tm.available, capped: noTm.capped.tm }).toEqual({
      available: false,
      capped: false,
    })
    const noRxm = await built(`[${Array.from({ length: 2048 }, (_, i) => i).join(', ')}]`)
    expect({ available: noRxm.statuses.rxm.available, capped: noRxm.capped.rxm }).toEqual({
      available: false,
      capped: false,
    })
  }, 90_000)

  it('drives the λ leg to a normal form and decodes the λ and TM legs', async () => {
    const { replies, worker } = await askAll(compile('let x = 40; x + 2'))
    worker.terminate()
    const reply = replies.at(-1)
    expect(reply?.kind).toBe('result')
    if (reply?.kind !== 'result') return

    expect(reply.gen).toBe(1)
    expect(reply.legs.lambda.status.run).toBe('Ended')
    expect(reply.legs.lambda.state?.step).toBe(7)
    expect(reply.legs.lambda.value).toEqual({ Value: { text: '42' } })
    expect(reply.legs.tm.status.total_steps).toBe(2870)
    expect(reply.legs.tm.value).toEqual({ Value: { text: '42' } })
  })

  it('reads a named value at the depth limit and refuses a deeper value in rxm', async () => {
    for (const layers of [511, 512]) {
      const src = `enum Peano { Z, S(Peano) } let mut n = Peano::Z;
        for _i in 0..${layers} { n = Peano::S(n); } n`
      const { replies, worker } = await askAll(compile(src, 1, 'binary'))
      worker.terminate()
      const reply = replies.at(-1)
      if (reply?.kind !== 'result') throw new Error(`the run ended in ${reply?.kind}, not result`)

      const expected =
        layers === 511 ? { Value: { text: `${'S('.repeat(layers)}Z${')'.repeat(layers)}` } } : 'Undecodable'
      expect(reply.legs.rxm.value).toEqual(expected)
    }
  }, 70_000)

  it('prints a struct inside an enum through all three worker legs', async () => {
    const src = 'struct Box<T> { value: T } enum Result { Ok(Box<Bool>) } Result::Ok(Box { value: true })'
    const { replies, worker } = await askAll(compile(src, 1, 'binary'))
    worker.terminate()
    const reply = replies.at(-1)
    if (reply?.kind !== 'result') throw new Error(`the run ended in ${reply?.kind}, not result`)

    const expected = { Value: { text: 'Ok(Box { value: true })' } }
    expect(reply.legs.lambda.value).toEqual(expected)
    expect(reply.legs.rxm.value).toEqual(expected)
    expect(reply.legs.tm.value).toEqual(expected)
  })

  it('answers no-session with diagnostics for a program that does not analyze', async () => {
    const { replies, worker } = await askAll(compile('let x = ;'))
    worker.terminate()
    const reply = replies.at(-1)
    expect(reply?.kind).toBe('no-session')
    if (reply?.kind !== 'no-session') return
    expect(reply.diagnostics.length).toBeGreaterThan(0)
    expect(reply.diagnostics[0]?.severity).toBe('Error')
  })

  it('still answers for the TM leg when the λ backend declines', async () => {
    const src = 'let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)'
    const { replies, worker } = await askAll(compile(src))
    worker.terminate()
    const reply = replies.at(-1)
    expect(reply?.kind).toBe('result')
    if (reply?.kind !== 'result') return
    expect(reply.legs.lambda.status.available).toBe(false)
    expect(reply.legs.lambda.status.reason).not.toBe('')
    expect(reply.legs.tm.status.available).toBe(true)
    // The TM leg captures `n` by reference (`defunc` boxes a mutable that a closure captures), so
    // `apply0(f)` reads `n`'s value at the point `g(0)` runs — after `n = 10` — giving `0 + 10`. That
    // mutable capture is exactly why the λ leg declines this program instead.
    expect(reply.legs.tm.value).toEqual({ Value: { text: '10' } })
  })

  // `sourceSpan` is a Session method, so only the worker can turn `status.node` into a range. Without
  // this the refusal names a node the main thread has no way to look up.
  it('resolves the refused node to a source span', async () => {
    const src = 'let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)'
    const { replies, worker } = await askAll(compile(src))
    worker.terminate()
    const reply = replies.at(-1)
    expect(reply?.kind).toBe('result')
    if (reply?.kind !== 'result') return
    expect(reply.legs.lambda.status.node).not.toBeNull()
    expect(reply.legs.lambda.declinedSpan).not.toBeNull()
    const span = reply.legs.lambda.declinedSpan
    if (!span) return
    expect(span.end).toBeGreaterThan(span.start)
    expect(span.end).toBeLessThanOrEqual(src.length)
  })

  it('carries the generation back unchanged', async () => {
    const { replies, worker } = await askAll(compile('let x = 40; x + 2', 7))
    worker.terminate()
    // Every reply carries `gen`, not only the last one — checking only `replies.at(-1)` would let a
    // mutant that hardcodes the generation in one reply kind survive.
    expect(replies.every((r) => genOf(r) === 7)).toBe(true)
  })

  // `compile` throws by design for a name `EncodingKind::parse` rejects (`redextape-wasm`'s own
  // `compile` doc) — the reachable trigger for the whole class of thrown-session-call defects this
  // variant exists to catch.
  it('reports a thrown session call instead of going silent', async () => {
    const { replies, worker } = await askAll({
      kind: 'compile',
      gen: 1,
      src: 'let x = 40; x + 2',
      encoding: 'nonsense',
      clif: null,
      asm: null,
    })
    worker.terminate()
    const err = replies.find((r) => r.kind === 'worker-error')
    expect(err).toBeDefined()
    expect(err?.kind === 'worker-error' && err.message).toContain('encoding')
  })
})

describe('session-worker recording', () => {
  it('sends compiled first, then frames, then the result', async () => {
    const { replies, worker } = await askAll(compile('let x = 40; x + 2'))
    worker.terminate()
    expect(replies[0]?.kind).toBe('compiled')
    expect(replies.at(-1)?.kind).toBe('result')
    expect(replies.some((r) => r.kind === 'frames' && r.leg === 'lambda')).toBe(true)
    expect(replies.some((r) => r.kind === 'frames' && r.leg === 'tm')).toBe(true)
  })

  it('records λ, then rxm, then TM, each in turn', async () => {
    const { replies, worker } = await askAll(
      compile('let mut n = 4; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc'),
    )
    worker.terminate()
    const legs = replies.flatMap((r) => (r.kind === 'frames' ? [r.leg] : []))
    // λ records in several replies, so a leg that started before λ finished would put its replies between two of λ's.
    expect(legs.filter((leg) => leg === 'lambda').length).toBeGreaterThan(1)
    // The legs in the order their replies arrived, each run of one leg's replies taken once.
    expect(legs.filter((leg, i) => leg !== legs[i - 1])).toEqual(['lambda', 'rxm', 'tm'])
  })

  it('records a frame per β-step plus the initial term', async () => {
    const { replies, worker } = await askAll(compile('let x = 40; x + 2'))
    worker.terminate()
    const frames = builtFrames(replies, 'lambda')
    // The run is 7 β-steps, so 8 frames: step 0 through step 7.
    expect(frames.length).toBe(8)
    expect(frames[0]?.step).toBe(0)
    expect(frames.at(-1)?.step).toBe(7)
    const last = replies.filter((r) => r.kind === 'frames' && r.leg === 'lambda').at(-1)
    expect(last?.kind === 'frames' && last?.leg === 'lambda' && last.done).toBe('ended')
  })

  it('sends the TM program and its tape names once, on compiled', async () => {
    const { replies, worker } = await askAll(compile('let x = 40; x + 2'))
    worker.terminate()
    const compiled = replies.find((r) => r.kind === 'compiled')
    expect(compiled?.kind === 'compiled' && compiled.programs.tm?.tapeNames).toEqual([
      'REG',
      'WORK',
      'STACK',
      'HEAP',
      'BOX',
    ])
    expect(compiled?.kind === 'compiled' && compiled.programs.tm?.program.tapes).toBe(5)
    expect(replies.filter((r) => r.kind === 'compiled').length).toBe(1)
  })

  it('records TM frames from step 0 even though compile already ran the TM leg', async () => {
    const { replies, worker } = await askAll(compile('[1, 2]'))
    worker.terminate()
    const frames = builtFrames(replies, 'tm')
    expect(frames[0]?.step).toBe(0)
    expect(frames[1]?.step).toBe(1)
    expect(frames.at(-1)?.step).toBeGreaterThan(100)
  })

  // A declined λ leg must still leave a complete TM history: `Session`'s `lambdaState`, `lambdaValue`,
  // `stepLambda` and `lambdaTree` throw for a declined leg, so the worker checks `lambdaStatus().available`
  // before each (the leg's `available`, which the stream engine asks before it records, and `session-worker.ts` for the
  // rest).
  it('still records the TM leg when the λ backend declines', async () => {
    const src = 'let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)'
    const { replies, worker } = await askAll(compile(src))
    worker.terminate()
    const compiled = replies.find((r) => r.kind === 'compiled')
    expect(compiled?.kind === 'compiled' && compiled.statuses.lambda.available).toBe(false)
    expect(replies.flatMap((r) => (r.kind === 'frames' && r.leg === 'lambda' ? r.frames : [])).length).toBe(0)
    expect(replies.flatMap((r) => (r.kind === 'frames' && r.leg === 'tm' ? r.frames : [])).length).toBeGreaterThan(0)
    expect(replies.at(-1)?.kind).toBe('result')
  })

  // `num200`, from `frame_cost_probe`. The mirror image: a live λ leg and a declined TM leg.
  it('still records the λ leg when the TM backend declines', async () => {
    const { replies, worker } = await askAll(compile('let x = 200; x + 1'))
    worker.terminate()
    const compiled = replies.find((r) => r.kind === 'compiled')
    expect(compiled?.kind === 'compiled' && compiled.statuses.tm.available).toBe(false)
    expect(replies.flatMap((r) => (r.kind === 'frames' && r.leg === 'lambda' ? r.frames : [])).length).toBeGreaterThan(
      0,
    )
    // The mirror of the λ-declines test above, which asserts the λ `frames` are exactly 0. Here the TM
    // leg is the one declining, so the TM `frames` must be exactly 0 and `programs.tm` must be the specific
    // null value the decline guard produces, not merely absent from the reply.
    expect(replies.flatMap((r) => (r.kind === 'frames' && r.leg === 'tm' ? r.frames : [])).length).toBe(0)
    expect(compiled?.kind === 'compiled' && compiled.programs.tm).toBeNull()
    expect(replies.at(-1)?.kind).toBe('result')
  })

  it('frames are rendered at FRAME_BYTES, not the readout budget', async () => {
    // `[1, 2, 3]`'s λ frames max out at 141 characters — identical at `FRAME_BYTES` (512) and
    // `LAMBDA_BYTE_BUDGET` (65,536) alike, so that fixture cannot tell the two budgets apart.
    // `let x = 200; x + 1` renders all 8 of its λ frames at up to 1,050 characters untruncated, which
    // is over `FRAME_BYTES` and under `LAMBDA_BYTE_BUDGET` — a mutant that swapped the budget constant
    // in the record loop would leave frames longer than 512 and this test would catch it.
    const { replies, worker } = await askAll(compile('let x = 200; x + 1'))
    worker.terminate()
    const frames = builtFrames(replies, 'lambda')
    expect(frames.length).toBeGreaterThan(0)
    for (const f of frames) expect(f.text.length).toBeLessThanOrEqual(512)
  })

  it('abandons a superseded run without replying for it', async () => {
    const worker = new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' })
    const seen: RunReply[] = []
    // Resolved on generation 1's FIRST λ `frames` reply — the moment its recording has posted one
    // `RECORD_CHUNK` and suspended at `await yieldToEventLoop()`, its books still generation 1's.
    // Posting generation 2 only after this point (not immediately, back-to-back) is what makes a
    // stale chunk reachable: a `compile` posted right away can land before the worker's wasm init
    // (`ready`) even resolves, in which case generation 1 never becomes live and never records at all.
    let resolveGen1Recording: () => void
    const gen1Recording = new Promise<void>((resolve) => {
      resolveGen1Recording = resolve
    })
    const done = new Promise<void>((resolve) => {
      worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
        seen.push(e.data)
        if (genOf(e.data) === 1 && e.data.kind === 'frames' && e.data.leg === 'lambda') resolveGen1Recording()
        if (genOf(e.data) === 2 && (e.data.kind === 'result' || e.data.kind === 'no-session')) resolve()
      })
    })
    worker.postMessage({
      kind: 'compile',
      gen: 1,
      // `sum(20)`: ~1,706 β-steps, seven `RECORD_CHUNK` (256) chunks — unlike `sum(5)`, which finishes
      // inside its first chunk and never reaches `await yieldToEventLoop()` at all. Seven suspension
      // points, not one, because landing generation 2 in the single window a smaller fixture offers is
      // a race against this test's own scheduling overhead; seven windows make it reliable.
      src: 'fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(20)',
      encoding: 'unary',
      clif: null,
      asm: null,
    })
    await gen1Recording
    worker.postMessage({ kind: 'compile', gen: 2, src: 'let x = 40; x + 2', encoding: 'unary', clif: null, asm: null })
    await done
    worker.terminate()
    // Generation 2 completed, so nothing from generation 1 may arrive after it — a stale reply here
    // would mean a superseded loop kept touching a session that had been freed.
    const lastGen2 = seen.findIndex((r) => genOf(r) === 2 && (r.kind === 'result' || r.kind === 'no-session'))
    expect(seen.slice(lastGen2).every((r) => genOf(r) === 2)).toBe(true)
    expect(seen.some((r) => genOf(r) === 2 && r.kind === 'result')).toBe(true)
    // Generation 2 must have actually RECORDED, not merely replied. Without this the test passes
    // when gen 2's recording is suppressed by gen 1's stale books and `result` reports the
    // unstepped initial term as the answer.
    const gen2Frames = seen.flatMap((r) => (r.kind === 'frames' && r.leg === 'lambda' && r.gen === 2 ? r.frames : []))
    expect(gen2Frames.length).toBeGreaterThan(1)
    expect(gen2Frames.at(-1)?.step).toBeGreaterThan(0)
    const gen2Result = seen.find((r) => genOf(r) === 2 && r.kind === 'result')
    expect(gen2Result?.kind === 'result' && gen2Result.legs.lambda.status.run).toBe('Ended')
  })

  /**
   * **AN `extend` IS `continue` ALONE, AND A `run` RECORDS ONLY A LEG STILL GOING** (hidden-recording spec §5.2), so
   * of a leg that ended each posts nothing. A `lambda-tree` request closes the case: the worker takes it after both,
   * and its reply comes after anything either posted.
   */
  it('an extend or a run of a leg that ended posts nothing', async () => {
    const { replies: built, worker } = await askAll(compile('let x = 40; x + 2'))
    const last = built.filter((r) => r.kind === 'frames' && r.leg === 'lambda').at(-1)
    expect(last?.kind === 'frames' && last.done, 'precondition: the λ leg ended').toBe('ended')
    const replies: RunReply[] = []
    const answered = new Promise<void>((resolve) => {
      worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
        replies.push(e.data)
        if (e.data.kind === 'lambda-tree') resolve()
      })
    })
    worker.postMessage({ kind: 'extend', gen: 1, leg: 'lambda', epoch: 0 })
    worker.postMessage({ kind: 'run', gen: 1, leg: 'lambda', epoch: 0, to: null })
    worker.postMessage({ kind: 'lambda-tree', gen: 1, step: 0, budget: 100 })
    await answered
    worker.terminate()
    expect(replies.map((r) => r.kind)).toEqual(['lambda-tree'])
  })
})

/** `LONG_SRC` over a list twice as long, whose λ leg is still unfinished a chunk past its first fill. */
const LONGER_SRC = LONG_SRC.replace('].map', ', 3, 1, 2, 4, 3, 1, 2, 4, 3, 1, 2, 4, 3, 1, 2, 4].map')

/** The hidden-recording spec's example: its λ leg declines its literal, and its rxm leg records many chunks. */
const EXAMPLE = 'let mut n = 100000; while n > 0 { n = n - 1; } n'

/** A recording is waited on in stages of this many frames, each within `until`'s one bound. */
const STAGE = 37_000

type ResultReply = Extract<RunReply, { kind: 'result' }>

/** One chunk as `watch` keeps it: its place among the replies, its leg, generation and epoch, steps, charge and end. */
type Chunk = {
  at: number
  leg: Leg
  gen: number
  epoch: number
  steps: number[]
  /** The chunk's charge, and its last frame's, each frame's by its leg's `LEG_FRAME_BYTES`. */
  bytes: number
  tail: number
  done: RecordEnd | null
}

/** The charges of `reply`'s frames, in order. */
const chargesOf = <L extends Leg>(reply: FramesReply<L>): number[] => reply.frames.map(LEG_FRAME_BYTES[reply.leg])

/** The charge of the step-0 frame the `compiled` reply among `replies` carried for `leg`, 0 for none. */
const firstCharge = <K extends EagerLeg>(replies: readonly RunReply[], leg: K): number =>
  builtFirst(replies, leg).reduce((sum, f) => sum + LEG_FRAME_BYTES[leg](f), 0)

/**
 * A worker of its own, as `askUntil` makes one, and every reply it posts, for cases that post as they go. **EVERY WAIT
 * IS `until` AT ITS DEFAULT, IN STAGES OF `STAGE` FRAMES**, so that a long recording is waited on as long as it moves
 * and a stage that records nothing fails. **EACH CHUNK IS KEPT AS ITS STEPS AND CHARGE** (`chunks`), and a long run's
 * TM and rxm replies without their frames (`light`): such a leg posts too many frames to keep whole. **`capped` MAKES
 * IT `capped-session-worker.ts`**, whose TM and rxm runs stop at `STEP_CAP`.
 */
function watch({ light = false, capped = false } = {}) {
  const worker = capped
    ? new Worker(new URL('./capped-session-worker.ts', import.meta.url), { type: 'module' })
    : new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' })
  paceRuns(worker)
  const replies: RunReply[] = []
  const recorded: Chunk[] = []
  let frames = 0
  let error: string | null = null
  worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
    const r = e.data
    if (r.kind === 'worker-error') error = r.message
    if (r.kind === 'frames') {
      frames += r.frames.length
      const charges = chargesOf(r)
      recorded.push({
        at: replies.length,
        leg: r.leg,
        gen: r.gen,
        epoch: r.epoch,
        steps: r.frames.map((f) => f.step),
        bytes: charges.reduce((sum, c) => sum + c, 0),
        tail: charges.at(-1) ?? 0,
        done: r.done,
      })
    }
    replies.push(light && r.kind === 'frames' && r.leg !== 'lambda' ? { ...r, frames: [] } : r)
  })
  /** Until `holds`, in stages; a `worker-error` ends the wait and fails it. */
  const settle = async (holds: () => boolean, what: string): Promise<void> => {
    const over = () => holds() || error !== null
    for (let from = frames; !over(); from = frames) await until(() => over() || frames >= from + STAGE, what)
    if (error !== null) throw new Error(`the worker threw: ${error}`)
  }
  /** `leg`'s chunks of generation `gen` under `epoch`, in order. */
  const chunksOf = (leg: Leg, epoch = 0, gen = 1): Chunk[] =>
    recorded.filter((c) => c.leg === leg && c.epoch === epoch && c.gen === gen)
  /** Post `req`, and wait for a reply `answers` says is its: the worker posts it after every chunk it posted before. */
  const roundTrip = async (req: RunRequest, answers: (r: RunReply) => boolean, what: string): Promise<void> => {
    const before = replies.filter(answers).length
    worker.postMessage(req)
    await settle(() => replies.filter(answers).length > before, what)
  }
  return {
    worker,
    replies,
    post: (req: RunRequest) => worker.postMessage(req),
    settle,
    results: () => replies.filter((r): r is ResultReply => r.kind === 'result'),
    chunks: chunksOf,
    /** The newest step `leg` has recorded under `epoch`, -1 before any. */
    newest: (leg: Leg, epoch = 0, gen = 1): number =>
      chunksOf(leg, epoch, gen)
        .findLast((c) => c.steps.length > 0)
        ?.steps.at(-1) ?? -1,
    /**
     * The chunk that ended `leg`'s fill under `epoch` (`fillEndIn`), a build's charged from the step-0 frame its
     * `compiled` reply carried.
     */
    fillEnd: (leg: EagerLeg, epoch = 0, gen = 1): Chunk | undefined => {
      const built = replies.filter((r) => genOf(r) === gen)
      const all = chunksOf(leg, epoch, gen)
      return all[fillEndIn(all, epoch === 0 ? firstCharge(built, leg) : 0)]
    },
    /** A `lambda-tree` round trip at `step` for generation `gen`, whose λ leg must be there to answer. */
    tree: (what: string, gen = 1, step = 0) =>
      roundTrip({ kind: 'lambda-tree', gen, step, budget: 100 }, (r) => r.kind === 'lambda-tree', what),
    /** A `clif-load` round trip, which the worker answers whatever it holds. */
    loaded: (what: string) =>
      roundTrip({ kind: 'clif-load', gen: 1 }, (r) => r.kind === 'clif-load' && r.state !== 'loading', what),
  }
}

/** `leg`'s chunks recorded under `epoch`, in order. */
const chunks = (replies: readonly RunReply[], leg: Leg, epoch: number): FramesReply[] =>
  replies.filter((r): r is FramesReply => r.kind === 'frames' && r.leg === leg && r.epoch === epoch)

/** Whether `leg`'s recording under `epoch` has stopped. */
const stopped = (replies: readonly RunReply[], leg: Leg, epoch: number): boolean =>
  (chunks(replies, leg, epoch).at(-1)?.done ?? null) !== null

/**
 * `leg`'s frames under `epoch` up to its fill's end, and how that ended: an end of the leg, or `null` at its window.
 * **A BUILD'S FILL STARTS WITH THE STEP-0 FRAME ITS `compiled` REPLY CARRIED**, its chunks recording on from step 1,
 * and is charged from it; a rewind's chunks carry their step 0 themselves.
 */
const fill = (
  replies: readonly RunReply[],
  leg: EagerLeg,
  epoch: number,
): { frames: unknown[]; done: RecordEnd | null } => {
  const all = chunks(replies, leg, epoch)
  const end = fillEndIn(all.map(chargedOf), epoch === 0 ? firstCharge(replies, leg) : 0)
  const taken = end === -1 ? all : all.slice(0, end + 1)
  const first = epoch === 0 ? builtFirst(replies, leg) : []
  return { frames: [...first, ...taken.flatMap((c): unknown[] => c.frames)], done: taken.at(-1)?.done ?? null }
}

/**
 * The stream engine on the worker (hidden-recording spec §5.1-§5.3): each leg's first fill, then recording that follows
 * the page's play head, and ⏭'s `run` to an end.
 */
describe('session-worker streams', () => {
  /**
   * **A FIRST FILL IS ONE WINDOW, WHATEVER COMES AFTER IT** (spec §5.1, plan call P4): a leg records until its charge
   * reaches `HISTORY_BYTES`, and its last chunk says no end, or until it ends. The build's `result` comes after every
   * fill, and with no head posted nothing records after it, which a round trip shows.
   */
  it('a compile’s first fills each record one window, then a result', async () => {
    const w = watch({ light: true })
    try {
      w.post(compile(LONG_SRC))
      await w.settle(() => w.results().length === 1, 'the build’s result')
      const result = w.replies.indexOf(w.results()[0] as RunReply)
      for (const leg of ['lambda', 'tm'] as const) {
        const end = w.fillEnd(leg)
        expect(end?.done, `${leg}'s fill ends with no end said`).toBeNull()
        const charge =
          firstCharge(w.replies, leg) +
          w.chunks(leg).reduce((sum, c) => sum + (c.at <= (end?.at ?? -1) ? c.bytes : 0), 0)
        expect(charge, `${leg}'s fill reaches its window`).toBeGreaterThanOrEqual(HISTORY_BYTES)
        expect(charge - (end?.tail ?? 0), `${leg}'s fill stops at its window`).toBeLessThan(HISTORY_BYTES)
        expect(w.chunks(leg).at(-1), `no ${leg} chunk after its fill`).toBe(end)
        expect(end?.at ?? Number.POSITIVE_INFINITY).toBeLessThan(result)
      }
      expect(w.fillEnd('rxm')?.done, 'precondition: the rxm leg ends inside its fill').toBe('ended')
      await w.tree('a round trip after the result')
      expect(w.replies.slice(result + 1).map((r) => r.kind)).toEqual(['lambda-tree'])
    } finally {
      w.worker.terminate()
    }
  }, 90_000)

  /**
   * **A HEAD AT A LEG'S FRONTIER BRINGS MORE FRAMES, TO THE HIGH MARK** (spec §5.3): with no lookahead past the head
   * the leg records on until the charge past the head's chunk reaches `LOOKAHEAD_HIGH`, and pauses there. The control
   * is a round trip before the head, which brings no frame.
   */
  it('a head at a leg’s frontier brings more frames', async () => {
    const w = watch({ light: true })
    try {
      w.post(compile(LONG_SRC))
      await w.settle(() => w.results().length === 1, 'the build’s result')
      const result = w.replies.indexOf(w.results()[0] as RunReply)
      await w.tree('a round trip before the head')
      expect(
        w.replies.slice(result + 1).map((r) => r.kind),
        'no frame without a head',
      ).toEqual(['lambda-tree'])
      const from = w.chunks('tm').length
      const head = w.newest('tm')
      w.post({ kind: 'head', gen: 1, leg: 'tm', epoch: 0, step: head, playing: false, shown: true, oldest: 0 })
      const past = () => w.chunks('tm').slice(from)
      const charge = () => past().reduce((sum, c) => sum + c.bytes, 0)
      await w.settle(() => charge() >= LOOKAHEAD_HIGH, 'the TM leg to record its high mark past the head')
      await w.tree('a round trip after the high mark')
      const steps = past().flatMap((c) => c.steps)
      expect(steps.findIndex((step, i) => step !== head + 1 + i)).toBe(-1)
      expect(charge() - (past().at(-1)?.tail ?? 0), 'paused at the high mark').toBeLessThan(LOOKAHEAD_HIGH)
      expect(past().every((c) => c.done === null)).toBe(true)
    } finally {
      w.worker.terminate()
    }
  }, 90_000)

  /**
   * ⏭'s `run` (spec §5.2): the leg records on past its first fill, paced to its head, to its end, whose chunk says so,
   * and a `result` follows (plan call P3). `EXAMPLE`'s rxm leg fills its window and halts at its compile's last step.
   */
  it('a run records an rxm leg to its end and the last reply’s done is ended', async () => {
    const w = watch({ light: true })
    try {
      w.post(compile(EXAMPLE, 1, 'binary'))
      await w.settle(() => w.results().length === 1, 'the build’s result')
      expect(w.fillEnd('rxm')?.done, 'precondition: the rxm leg fills its window').toBeNull()
      const from = w.chunks('rxm').length
      w.post({ kind: 'run', gen: 1, leg: 'rxm', epoch: 0, to: null })
      await w.settle(() => w.results().length === 2, 'the result the run’s end posts')
      const run = w.chunks('rxm').slice(from)
      expect(run.map((c) => c.done).filter((d) => d !== null)).toEqual(['ended'])
      expect(run.at(-1)?.done).toBe('ended')
      const steps = [0, ...w.chunks('rxm').flatMap((c) => c.steps)]
      expect(steps.findIndex((step, i) => step !== i)).toBe(-1)
      const compiled = w.replies.find((r) => r.kind === 'compiled')
      expect(steps.at(-1)).toBe(compiled?.kind === 'compiled' ? compiled.statuses.rxm.total_steps : Number.NaN)
      expect(run.at(-1)?.at ?? Number.POSITIVE_INFINITY).toBeLessThan(w.replies.indexOf(w.results()[1] as RunReply))
    } finally {
      w.worker.terminate()
    }
  }, 90_000)

  /**
   * **`continue` RAISES A CAPPED LEG'S CAP ONCE AND POSTS NOTHING ITSELF** (spec §5.2, §11 call 25), on the capped
   * worker: the TM leg's first fill stops at the cap, an `extend` records it on past it, and the one `result` after
   * the `extend` comes with the leg's next end, where ⏭'s `run` stops at the raised cap.
   */
  it('an extend on a capped leg records on, and a result follows only at its next done', async () => {
    const w = watch({ light: true, capped: true })
    try {
      w.post(compile(EXAMPLE, 1, 'binary'))
      await w.settle(() => w.results().length === 1, 'the build’s result')
      expect(
        { done: w.fillEnd('tm')?.done, step: w.newest('tm') },
        'precondition: the TM fill stops at the cap',
      ).toEqual({ done: 'capped', step: STEP_CAP })
      const extended = w.replies.length
      w.post({ kind: 'extend', gen: 1, leg: 'tm', epoch: 0 })
      await w.settle(() => w.newest('tm') > STEP_CAP, 'the TM leg to record past its cap')
      w.post({ kind: 'run', gen: 1, leg: 'tm', epoch: 0, to: null })
      const end = () => w.chunks('tm').find((c) => c.at >= extended && c.done !== null)
      await w.settle(() => end() !== undefined, 'the TM run to its next end')
      const at = end()?.at ?? Number.POSITIVE_INFINITY
      await w.settle(() => w.replies.slice(at).some((r) => r.kind === 'result'), 'the result at the next end')
      expect({ done: end()?.done, step: end()?.steps.at(-1) }, 'the next end').toEqual({
        done: 'capped',
        step: STEP_CAP + EXTEND_STEPS,
      })
      const results = w.replies.flatMap((r, i) => (i >= extended && r.kind === 'result' ? [i] : []))
      expect(results, 'one result since the extend, after the next end').toEqual([
        at + w.replies.slice(at).findIndex((r) => r.kind === 'result'),
      ])
    } finally {
      w.worker.terminate()
    }
  }, 90_000)
})

/**
 * The worker's `rewind` (hidden-recording spec §5.4): a leg goes back to step 0 and records its first fill again under
 * the epoch the request carries, which every frames reply then names; a λ rewind leaves the TM leg's cursor where it
 * stood.
 */
describe('session-worker rewind', () => {
  it('rewinds each leg of a session, and each records what its first fill did', async () => {
    const w = watch()
    try {
      w.post(compile('let x = 40; x + 2'))
      await w.settle(() => w.results().length === 1, 'the run’s result')
      // THE LEGS A RUN RECORDS: CLIF records only while a CLIF view is shown, and no view is shown here.
      for (const leg of EAGER_LEGS) {
        w.post({ kind: 'rewind', gen: 1, leg, epoch: 1 })
        await w.settle(() => stopped(w.replies, leg, 1), `the ${leg} leg’s rewound fill to stop`)
      }
      for (const leg of EAGER_LEGS) {
        const first = fill(w.replies, leg, 0)
        expect(first.frames.length, `the ${leg} leg’s first fill`).toBeGreaterThan(1)
        expect(fill(w.replies, leg, 1), `the ${leg} leg’s rewound fill`).toEqual(first)
      }
    } finally {
      w.worker.terminate()
    }
  })

  /**
   * **AN `extend` OF AN OLDER EPOCH, OR A `rewind` OF NO NEWER ONE, IS ONE THE PAGE CANNOT POST** (it raises the epoch
   * as it posts the `rewind`), so only a test reaches the worker's checks. `LONG_SRC`'s λ fill reaches its window with
   * no end; a fill that ended would post a `result` (plan call P3). A round trip closes the case.
   */
  it('posts no result of its own, and an extend or a rewind the page cannot post records nothing', async () => {
    const w = watch({ light: true })
    try {
      w.post(compile(LONG_SRC))
      await w.settle(() => w.results().length === 1, 'the run’s result')
      const at = w.replies.length
      w.post({ kind: 'rewind', gen: 1, leg: 'lambda', epoch: 1 })
      await w.settle(() => w.fillEnd('lambda', 1) !== undefined, 'the λ leg’s rewound fill to end')
      w.post({ kind: 'extend', gen: 1, leg: 'lambda', epoch: 0 })
      w.post({ kind: 'extend', gen: 1, leg: 'lambda', epoch: 1 })
      w.post({ kind: 'rewind', gen: 1, leg: 'lambda', epoch: 1 })
      await w.tree('the tree after both extends and the rewind')
      const after = w.replies.slice(at).map((r) => [r.kind, 'leg' in r ? r.leg : null, 'epoch' in r ? r.epoch : null])
      expect(after.at(-1)).toEqual(['lambda-tree', null, null])
      expect(
        after.slice(0, -1).every(([kind, leg, epoch]) => kind === 'frames' && leg === 'lambda' && epoch === 1),
      ).toBe(true)
      expect(w.chunks('lambda', 1).at(-1), 'nothing after the fill').toBe(w.fillEnd('lambda', 1))
      expect(fill(w.replies, 'lambda', 1)).toEqual(fill(w.replies, 'lambda', 0))
    } finally {
      w.worker.terminate()
    }
  }, 90_000)

  it('stops the recording a rewind replaces, and records the leg again from step 0 under the new epoch', async () => {
    const w = watch({ light: true })
    try {
      let asked = false
      w.worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
        if (e.data.kind !== 'frames' || e.data.leg !== 'tm' || asked) return
        asked = true
        w.post({ kind: 'rewind', gen: 1, leg: 'tm', epoch: 1 })
      })
      w.post(compile(LONG_SRC))
      await w.settle(() => w.fillEnd('tm', 1) !== undefined, 'the TM leg’s rewound fill to end')
      // THE REWIND LANDED DURING THE FIRST FILL: every chunk of it is unfinished.
      expect(w.chunks('tm', 0).length > 0 && w.chunks('tm', 0).every((c) => c.done === null)).toBe(true)
      expect(Math.max(...w.chunks('tm', 0).map((c) => c.at))).toBeLessThan(w.chunks('tm', 1)[0]?.at ?? -1)
      const steps = w.chunks('tm', 1).flatMap((c) => c.steps)
      expect(steps.length).toBeGreaterThan(STAGE)
      expect(steps.findIndex((step, i) => step !== i)).toBe(-1)
      expect(w.fillEnd('tm', 1)?.done, 'the rewound fill ends at its window').toBeNull()
    } finally {
      w.worker.terminate()
    }
  }, 90_000)

  /** **A λ RUN'S END DECIDES THE VALUE**, and a TM run to its end posts the `result` read after the λ rewind. */
  it('keeps a decided λ value in the next result after a λ rewind', async () => {
    const w = watch({ light: true })
    try {
      w.post(compile(LONG_SRC))
      await w.settle(() => w.results().length === 1, 'the run’s result')
      const firstFill = fill(w.replies, 'lambda', 0)
      expect(firstFill.done, 'precondition: the λ fill ends at its window').toBeNull()
      w.post({ kind: 'run', gen: 1, leg: 'lambda', epoch: 0, to: null })
      await w.settle(() => w.results().length === 2, 'the result the λ run’s end posts')
      expect(w.chunks('lambda').at(-1)?.done).toBe('ended')
      const decided = w.results().at(-1)?.legs.lambda
      expect(decided?.value).toEqual({ Value: { text: '[4, 2, 3, 5, 4, 2, 3, 5, 4, 2, 3, 5, 4, 2, 3, 5]' } })

      w.post({ kind: 'rewind', gen: 1, leg: 'lambda', epoch: 1 })
      await w.settle(() => w.fillEnd('lambda', 1) !== undefined, 'the λ leg’s rewound fill to end')
      expect(fill(w.replies, 'lambda', 1)).toEqual(firstFill)
      const tmAt = w.chunks('tm').length
      const tmLast = w.newest('tm')
      w.post({ kind: 'run', gen: 1, leg: 'tm', epoch: 0, to: null })
      await w.settle(() => w.results().length === 3, 'the result the TM run’s end posts')
      expect(w.results().at(-1)?.legs.lambda).toEqual(decided)
      // THE λ REWIND LEFT THE TM CURSOR WHERE IT STOOD: the TM leg's recording goes on from the step after its last.
      expect(
        w
          .chunks('tm')
          .slice(tmAt)
          .flatMap((c) => c.steps)[0],
      ).toBe(tmLast + 1)
    } finally {
      w.worker.terminate()
    }
  }, 90_000)

  /**
   * **A RUN TO A LEG'S END POSTS A `result`** (plan call P3): the rxm leg's, then the TM leg's, each where one is
   * wanted.
   */
  it('drops an unfinished λ count back to the rewound recording’s in the next result', async () => {
    const w = watch({ light: true })
    try {
      w.post(compile(LONGER_SRC))
      await w.settle(() => w.results().length === 1, 'the run’s result')
      const s0 = w.results()[0]?.legs.lambda
      const to = (s0?.state?.step ?? Number.NaN) + RECORD_CHUNK
      w.post({ kind: 'run', gen: 1, leg: 'lambda', epoch: 0, to })
      await w.settle(() => w.newest('lambda') >= to, 'the λ run to its step')
      w.post({ kind: 'run', gen: 1, leg: 'rxm', epoch: 0, to: null })
      await w.settle(() => w.results().length === 2, 'the result the rxm run’s end posts')
      const s1 = w.results()[1]?.legs.lambda
      // FURTHER ON AND STILL UNFINISHED, so the drop-back below is a step back and not a value. Past `to` by what the
      // leg recorded following its last head.
      expect([s0?.value, s1?.value]).toEqual(['Unfinished', 'Unfinished'])
      expect(s1?.state?.step).toBeGreaterThanOrEqual(to)

      w.post({ kind: 'rewind', gen: 1, leg: 'lambda', epoch: 1 })
      await w.settle(() => w.fillEnd('lambda', 1) !== undefined, 'the λ leg’s rewound fill to end')
      w.post({ kind: 'run', gen: 1, leg: 'tm', epoch: 0, to: null })
      await w.settle(() => w.results().length === 3, 'the result the TM run’s end posts')
      expect(w.results()[2]?.legs.lambda).toEqual(s0)
    } finally {
      w.worker.terminate()
    }
  }, 90_000)

  /**
   * **BEFORE THE GENERATION'S FIRST `result`, A LEG IN A REWIND'S FILL KEEPS THE PART THE REWIND FOUND**
   * (`keepInFlight`), there being no posted one. ↺ on the λ once its fill is over, then on the TM during its own fill:
   * the TM's rewind ends the build's last fill, so the build's `result` comes at once, while the λ fill records again.
   */
  it('keeps the λ part a rewind found in the generation’s first result, posted while its fill records again', async () => {
    const w = watch({ light: true })
    try {
      let rewound = false
      w.worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
        if (e.data.kind !== 'frames' || e.data.leg !== 'tm' || rewound) return
        rewound = true
        w.post({ kind: 'rewind', gen: 1, leg: 'lambda', epoch: 1 })
        w.post({ kind: 'rewind', gen: 1, leg: 'tm', epoch: 1 })
      })
      w.post(compile(LONG_SRC))
      await w.settle(() => w.fillEnd('lambda', 1) !== undefined, 'the λ leg’s rewound fill to end')
      const [first] = w.results()
      const at = w.replies.indexOf(first as RunReply)
      expect(at, 'precondition: the result came while the λ fill recorded again').toBeLessThan(
        w.fillEnd('lambda', 1)?.at ?? -1,
      )
      const found = (fill(w.replies, 'lambda', 0).frames.at(-1) as LambdaState | undefined)?.step
      expect({ step: first?.legs.lambda.state?.step, value: first?.legs.lambda.value }).toEqual({
        step: found,
        value: 'Unfinished',
      })
    } finally {
      w.worker.terminate()
    }
  }, 90_000)

  /**
   * **A `result` POSTED WHILE A REWOUND λ FILL RECORDS KEEPS THE λ PART THE LAST ONE POSTED** (`keepInFlight`'s
   * `posted`), not the rewound cursor's, which would say the leg went back. A TM run to one and a half high marks
   * short of its end, which then follows its last head to its high mark, short of the end, and a TM head two replies
   * behind the newest once it is quiet, puts TM in the refill group, served before the λ fill (plan call P2), so TM's
   * end posts that `result`.
   */
  it('keeps the λ part the last result posted in a result posted while a λ rewind records', async () => {
    const w = watch({ light: true })
    try {
      w.post(compile(LONG_SRC, 1, 'binary'))
      await w.settle(() => w.results().length === 1, 'the run’s result')
      const [built] = w.results()
      const compiled = w.replies.find((r) => r.kind === 'compiled')
      const total = compiled?.kind === 'compiled' ? (compiled.statuses.tm.total_steps ?? 0) : 0
      expect(total, 'precondition: compile ran the TM leg to its end').toBeGreaterThan(0)
      const filled = w.chunks('tm')
      const perFrame = filled.reduce((sum, c) => sum + c.bytes, 0) / filled.reduce((sum, c) => sum + c.steps.length, 0)
      const to = total - Math.floor((3 * LOOKAHEAD_HIGH) / 2 / perFrame)
      w.post({ kind: 'run', gen: 1, leg: 'tm', epoch: 0, to })
      await w.settle(() => w.newest('tm') >= to, 'the TM run to its step')
      for (let seen = Number.NaN; seen !== w.newest('tm'); ) {
        seen = w.newest('tm')
        await w.loaded('a round trip after the TM run reached its step')
      }
      const head = w.chunks('tm').at(-3)?.steps.at(-1) ?? -1
      w.post({ kind: 'rewind', gen: 1, leg: 'lambda', epoch: 1 })
      w.post({ kind: 'head', gen: 1, leg: 'tm', epoch: 0, step: head, playing: false, shown: true, oldest: 0 })
      await w.settle(() => w.fillEnd('lambda', 1) !== undefined, 'the λ leg’s rewound fill to end')
      expect(w.chunks('tm').at(-1)?.done, 'precondition: the TM leg ended within its high mark').toBe('ended')
      const posted = w.results()[1]
      expect(posted, 'precondition: TM’s end posted a result').toBeDefined()
      const at = w.replies.indexOf(posted as RunReply)
      expect(at, 'precondition: its result came while the λ fill recorded').toBeLessThan(
        w.fillEnd('lambda', 1)?.at ?? -1,
      )
      const cursor = w
        .chunks('lambda', 1)
        .filter((c) => c.at < at)
        .at(-1)
        ?.steps.at(-1)
      expect(cursor, 'precondition: the rewound cursor stood short of the step posted').toBeLessThan(
        built?.legs.lambda.state?.step ?? -1,
      )
      expect(posted?.legs.lambda).toEqual(built?.legs.lambda)
    } finally {
      w.worker.terminate()
    }
  }, 90_000)

  /**
   * **EACH BUILD STARTS ITS `result`s AFRESH** (`onCompile`'s prologue): the part the last generation posted, and the
   * one a rewind of it found before its first `result`, are another program's. Generation 1's TM is rewound before its
   * first fill, so the rewind finds its part; generation 2's is rewound during its first fill, which ends the build's
   * fills, so its first `result` comes while that leg records, where `keepInFlight` posts a part held for the leg:
   * either one left over would be posted for it.
   */
  it('posts a new generation’s own TM part in its first result, not the one the last posted or a rewind of it found', async () => {
    const w = watch({ light: true })
    try {
      w.worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
        const r = e.data
        if (r.kind !== 'frames' || r.epoch !== 0) return
        if (r.gen === 1 && r.leg === 'lambda' && w.chunks('lambda').length === 1)
          w.post({ kind: 'rewind', gen: 1, leg: 'tm', epoch: 1 })
        if (r.gen === 2 && r.leg === 'tm' && w.chunks('tm', 0, 2).length === 1)
          w.post({ kind: 'rewind', gen: 2, leg: 'tm', epoch: 1 })
      })
      const firstResult = (gen: number) => w.results().find((r) => r.gen === gen)
      const at = (r: RunReply | undefined) => w.replies.indexOf(r as RunReply)
      w.post(compile(LONG_SRC))
      await w.settle(() => firstResult(1) !== undefined, 'generation 1’s result')
      expect(w.chunks('tm', 0, 1), 'precondition: the TM rewind came before its first fill, and the result').toEqual([])
      const one = firstResult(1)

      w.post(compile(EXAMPLE, 2, 'binary'))
      await w.settle(() => w.fillEnd('tm', 1, 2) !== undefined, 'generation 2’s rewound TM fill to end')
      const two = firstResult(2)
      expect(at(two), 'precondition: generation 2’s first result came while its TM fill recorded').toBeLessThan(
        w.fillEnd('tm', 1, 2)?.at ?? -1,
      )
      const compiled = w.replies.find((r) => r.kind === 'compiled' && r.gen === 2)
      expect(one?.legs.tm.status, 'precondition: the two programs’ TM parts differ').not.toEqual(two?.legs.tm.status)
      expect(two?.legs.tm.status, 'generation 2’s first TM part').toEqual(
        compiled?.kind === 'compiled' ? compiled.statuses.tm : null,
      )
    } finally {
      w.worker.terminate()
    }
  }, 90_000)
})

/** A step `EXAMPLE`'s TM run passes only while nothing ends it: a fifth of the way to its 5,000,000-step cap. */
const UNSTOPPED = 1_000_000

/** ⏭'s requests on the stream engine: a `run` records the leg on, paced to its head, and a `stop` ends it. */
describe('session-worker run and stop', () => {
  /**
   * **THE STOP IS READ OFF THE RECORDING**, not off a page, whose own end of following holds the step it shows whatever
   * the worker does. After the stop the leg follows the last head its run was paced by (spec §5.1), so it stops at the
   * high mark past it: it posts no end and no `result`, and round trips that bring no frame show it settled. A head at
   * the settled newest step then brings frames to its high mark past it, and no further.
   */
  it('a stop ends a TM run of EXAMPLE short of its cap', async () => {
    const w = watch({ light: true })
    try {
      w.post(compile(EXAMPLE, 1, 'binary'))
      await w.settle(() => w.results().length === 1, 'the run’s result')
      const fillEnd = w.newest('tm')
      const from = w.chunks('tm').length
      const ended = () =>
        w
          .chunks('tm')
          .slice(from)
          .find((c) => c.done !== null)
      /** Round trips until one brings no TM frame. */
      const quiet = async (what: string) => {
        for (let seen = Number.NaN; seen !== w.newest('tm'); ) {
          seen = w.newest('tm')
          await w.loaded(what)
        }
      }
      w.post({ kind: 'run', gen: 1, leg: 'tm', epoch: 0, to: null })
      await w.settle(() => w.newest('tm') >= fillEnd + STAGE, 'the run to record a stage past the first fill')
      w.post({ kind: 'stop', gen: 1, leg: 'tm', epoch: 1 })
      const past = w.newest('tm') + STAGE
      await w.settle(
        () => w.newest('tm') >= past || ended() !== undefined,
        'the run to go on past a stop of another epoch',
      )
      expect(ended(), 'a stop of another epoch leaves the run going').toBeUndefined()

      w.post({ kind: 'stop', gen: 1, leg: 'tm', epoch: 0 })
      await quiet('a round trip after the stop')
      const head = w.newest('tm')
      expect(head).toBeLessThan(UNSTOPPED)
      expect(ended(), 'a stop posts no end').toBeUndefined()
      expect(w.results(), 'a stop posts no result').toHaveLength(1)

      const at = w.chunks('tm').length
      w.post({ kind: 'head', gen: 1, leg: 'tm', epoch: 0, step: head, playing: false, shown: true, oldest: 0 })
      await quiet('a round trip after the head')
      const after = w.chunks('tm').slice(at)
      const charge = after.reduce((sum, c) => sum + c.bytes, 0)
      expect(charge, 'to the high mark past the head').toBeGreaterThanOrEqual(LOOKAHEAD_HIGH)
      expect(charge - (after.at(-1)?.tail ?? 0), 'and no further').toBeLessThan(LOOKAHEAD_HIGH)
      expect(ended()).toBeUndefined()
      expect(w.results()).toHaveLength(1)
    } finally {
      w.worker.terminate()
    }
  }, 90_000)

  /**
   * **THE RUN TAKES OVER THE FILL IN FLIGHT**: a fill on its own ends at its window short of `LONG_SRC`'s binary TM
   * end, so an `ended` fill is one the run lifted. A round trip closes the case.
   */
  it('a run during a rewind’s fill records the leg on to its end, and a result follows', async () => {
    const w = watch({ light: true })
    try {
      w.post(compile(LONG_SRC, 1, 'binary'))
      await w.settle(() => w.results().length === 1, 'the run’s result')
      expect(w.fillEnd('tm')?.done, 'precondition: the TM leg’s first fill ends at its window').toBeNull()
      let asked = false
      w.worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
        if (e.data.kind !== 'frames' || e.data.leg !== 'tm' || e.data.epoch !== 1 || asked) return
        asked = true
        w.post({ kind: 'run', gen: 1, leg: 'tm', epoch: 1, to: null })
      })
      w.post({ kind: 'rewind', gen: 1, leg: 'tm', epoch: 1 })
      await w.settle(() => w.chunks('tm', 1).some((c) => c.done !== null), 'the rewound fill to end')
      expect(
        w.chunks('tm', 1).flatMap((c) => (c.done !== null ? [c.done] : [])),
        'the fill’s ends',
      ).toEqual(['ended'])
      const end = w.chunks('tm', 1).at(-1)?.at ?? Number.NaN
      await w.tree('the tree after the fill’s end')
      expect(w.replies.slice(end).map((r) => r.kind)).toEqual(['frames', 'result', 'lambda-tree'])
      expect(w.results().at(-1)?.legs.tm.status.run, 'the result holds the TM leg’s end').toBe('Ended')
    } finally {
      w.worker.terminate()
    }
  }, 90_000)

  /**
   * **A `run` OF A STALE EPOCH IS ONE THE PAGE CANNOT POST** (it posts the leg's own), so only a test reaches the
   * worker's check. A `run` of the leg's epoch after it is the case's control, on a λ fill that ended at its window;
   * a round trip closes each.
   */
  it('a run of a stale epoch posts nothing, where one of the leg’s epoch records on and posts a result', async () => {
    const w = watch({ light: true })
    try {
      w.post(compile(LONG_SRC))
      await w.settle(() => w.results().length === 1, 'the run’s result')
      w.post({ kind: 'rewind', gen: 1, leg: 'lambda', epoch: 1 })
      await w.settle(() => w.fillEnd('lambda', 1) !== undefined, 'the λ leg’s rewound fill to end')
      expect(w.fillEnd('lambda', 1)?.done, 'precondition: the rewound fill ends at its window').toBeNull()
      const at = w.replies.length
      w.post({ kind: 'run', gen: 1, leg: 'lambda', epoch: 0, to: null })
      await w.tree('the tree after the stale run')
      expect(
        w.replies.slice(at).map((r) => r.kind),
        'the stale run',
      ).toEqual(['lambda-tree'])
      w.post({ kind: 'run', gen: 1, leg: 'lambda', epoch: 1, to: null })
      await w.settle(() => w.results().length === 2, 'the result the run’s end posts')
      await w.tree('the tree after the result')
      const run = w.replies.slice(at + 1).map((r) => [r.kind, 'leg' in r ? r.leg : null, 'epoch' in r ? r.epoch : null])
      expect(run.slice(-2)).toEqual([
        ['result', null, null],
        ['lambda-tree', null, null],
      ])
      expect(run.slice(0, -2).every(([kind, leg, epoch]) => kind === 'frames' && leg === 'lambda' && epoch === 1)).toBe(
        true,
      )
      expect(w.chunks('lambda', 1).at(-1)?.done).toBe('ended')
    } finally {
      w.worker.terminate()
    }
  }, 90_000)
})

/**
 * **THE λ LEG FORGETS THE CHECKPOINTS BELOW THE OLDEST STEP THE PAGE KEEPS** (spec §5.5, call 26). A checkpoint is kept
 * every 256 steps, so a chunk after a head whose `oldest` is 1,000 keeps step 0's and those from 768 on: a tree asked
 * for at step 300 is answered at that floor, and one at 1,000, the oldest step itself, or at 1,100 where it was asked.
 */
describe('session-worker forgetting', () => {
  it('a λ chunk after a head forgets below its oldest step, and a tree before the floor is answered at it', async () => {
    const w = watch({ light: true })
    try {
      w.post(compile(LONG_SRC))
      await w.settle(() => w.results().length === 1, 'the build’s result')
      const before = w.chunks('lambda').length
      w.post({ kind: 'head', gen: 1, leg: 'lambda', epoch: 0, step: 1_300, playing: false, shown: true, oldest: 1_000 })
      await w.settle(() => w.chunks('lambda').length > before, 'a λ chunk after the head')
      expect(w.newest('lambda'), 'precondition: the λ leg recorded past step 1,100').toBeGreaterThan(1_100)
      const answered = async (step: number): Promise<number | undefined> => {
        await w.tree(`the tree at step ${step}`, 1, step)
        const reply = w.replies.findLast((r) => r.kind === 'lambda-tree')
        return reply?.kind === 'lambda-tree' ? reply.tree.step : undefined
      }
      expect(await answered(300)).toBe(768)
      expect(await answered(1_000)).toBe(1_000)
      expect(await answered(1_100)).toBe(1_100)
    } finally {
      w.worker.terminate()
    }
  }, 90_000)
})
