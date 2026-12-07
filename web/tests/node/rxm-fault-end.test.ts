import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, describe, expect, it } from 'vitest'
import { compile, initSync, type Session } from '../../../pkg/redextape_wasm.js'
import { History } from '../../src/history'
import {
  type FirstFrames,
  type FramesReply,
  HISTORY_BYTES,
  type Leg,
  type RunReply,
  RXM_WINDOW,
  rxmFrameBytes,
  rxmRecordEnd,
} from '../../src/protocol'
import { type RecordLeg, type StreamHost, Streams } from '../../src/streams'
import type { RxmState, RxmStatus } from '../../src/types'

/**
 * **AN RXM FAULT IS A STEP OF ITS OWN, AND THE RUN ENDS ON IT WITH NOTHING NEXT**, on the real `pkg/`. The faulting
 * instruction does not complete and moves no `pc`, so the step before it still names that instruction as the one about
 * to run, as it should: that step's frame keeps what it wrote and marks the faulting row next. The fault's own step,
 * one further on the same `pc`, says the run is over. `bad` takes the tail of an empty list at pc52, its second
 * `tail`, after pc51 writes `r2`.
 */

const pkg = (file: string) => readFileSync(fileURLToPath(new URL(`../../../pkg/${file}`, import.meta.url)))

const FAULTING = [
  'fn upto(n) { if n == 0 { nil } else { cons(n, upto(n - 1)) } }',
  'fn len(xs) { if is_empty(xs) { 0 } else { 1 + len(tail(xs)) } }',
  'fn sum(xs) { if is_empty(xs) { 0 } else { head(xs) + sum(tail(xs)) } }',
  'fn bad(xs) { head(tail(tail(xs))) }',
  'let a = upto(10); sum(a) + len(a) + bad(cons(1, nil))',
  '',
].join('\n')

/** The instruction that faults: `tail r1, r2` in `bad`. */
const FAULT_PC = 52
const GEN = 1

beforeAll(() => {
  initSync({ module: pkg('redextape_wasm_bg.wasm') })
})

function compiled(): Session {
  const { session } = compile(FAULTING, 'unary') as { session: Session | null }
  if (session === null) throw new Error('no session for the faulting program')
  return session
}

const status = (s: Session) => s.rxmStatus() as RxmStatus
const state = (s: Session) => s.rxmState(RXM_WINDOW) as RxmState

describe('an rxm run that faults', () => {
  it('counts the fault as a step, one past the step before it, on the same pc with nothing next', () => {
    const s = compiled()
    expect(status(s).available, 'precondition: the rxm leg runs').toBe(true)
    const frames = [state(s)]
    while (s.stepRxm()) frames.push(state(s))
    expect(status(s).run, 'precondition: the run ended').toBe('Ended')
    const [before, fault] = frames.slice(-2)
    const total = status(s).total_steps
    expect(total, "437 instructions and the fault, the count the browser tier's FAULTING shows").toBe(438)
    expect({ step: fault?.step, pc: fault?.pc, next: fault?.next, wrote: fault?.wrote }).toEqual({
      step: total,
      pc: FAULT_PC,
      next: null,
      wrote: null,
    })
    expect({ step: before?.step, pc: before?.pc, next: before?.next, wrote: before?.wrote }).toEqual({
      step: (total ?? 0) - 1,
      pc: FAULT_PC,
      next: FAULT_PC,
      wrote: 'r2',
    })
    expect(state(s), 'a step past the end moves nothing').toEqual(fault)
  })

  /**
   * The worker's rxm leg over the real session, recorded by `Streams` through a host that keeps its posts, and each
   * post pushed into a `History` as the page's `frames` arm does, after `compiled`'s step-0 frame. **THE LEG IS THE
   * WORKER'S, WRITTEN OUT AGAIN**, since `session-worker.ts` runs only as a worker, with no `endFrame`: the fault's
   * own step is the ring's newest frame, and the step before keeps its place. **SO IS THE PAGE'S ARM**, its push of
   * each frame and its `replaceNewest`: this case holds the leg on the real cursor, and `replies.test.ts` holds the
   * arm itself, `createReplies` over a stand-in session, which this file does not build again.
   */
  it('ends on the fault’s own step, with nothing next, and keeps the step before it', async () => {
    const s = compiled()
    const posts: FramesReply[] = []
    const host: StreamHost = {
      epoch: { lambda: 0, rxm: 0, tm: 0, clif: 0, asm: 0 } satisfies Record<Leg, number>,
      owns: (gen) => gen === GEN,
      post: (reply: RunReply) => {
        if (reply.kind === 'frames') posts.push(reply)
      },
      yieldToEventLoop: () => new Promise<void>((resolve) => setTimeout(resolve, 0)),
      memory: () => 0,
      result: () => undefined,
      failed: (_leg, _gen, thrown) => {
        throw thrown
      },
    }
    const rxm: RecordLeg<'rxm', Session> = {
      leg: 'rxm',
      handle: (gen) => (gen === GEN ? s : null),
      available: (x) => (x.rxmStatus() as RxmStatus).available,
      frame: (x) => x.rxmState(RXM_WINDOW) as RxmState,
      bytes: rxmFrameBytes,
      step: (x) => x.stepRxm(),
      end: (x) => rxmRecordEnd(x.rxmStatus() as RxmStatus),
      raise: () => undefined,
      rewind: (x) => x.rewindRxm(),
    }
    const none = <K extends Leg>(leg: K): RecordLeg<K, Session> => ({ ...rxm, leg, handle: () => null }) as never
    let first: FirstFrames | null = null
    await new Streams(host).build(GEN, { lambda: none('lambda'), rxm, tm: none('tm') }, (f) => {
      first = f
    })

    const hist = new History<RxmState>(HISTORY_BYTES)
    const zero = (first as FirstFrames | null)?.rxm ?? null
    expect(zero, 'precondition: compiled carries the step-0 frame').not.toBeNull()
    if (zero !== null) hist.push(zero, rxmFrameBytes(zero))
    for (const reply of posts) {
      if (reply.leg !== 'rxm') continue
      for (const f of reply.frames) hist.push(f, rxmFrameBytes(f))
      if (reply.endFrame !== undefined) hist.replaceNewest(reply.endFrame, rxmFrameBytes(reply.endFrame))
    }

    expect(posts.at(-1)?.done, 'precondition: the recording ended').toBe('ended')
    expect(
      posts.filter((p) => p.endFrame !== undefined),
      'no post carries an end frame',
    ).toEqual([])
    expect(hist.oldestStep, 'precondition: the ring kept the whole run').toBe(0)
    const total = status(s).total_steps
    hist.seek(hist.length - 1)
    const fault = hist.current
    expect({ newestStep: hist.newestStep, length: hist.length }).toEqual({
      newestStep: total,
      length: (total ?? 0) + 1,
    })
    expect({ step: fault?.step, pc: fault?.pc, next: fault?.next, wrote: fault?.wrote }).toEqual({
      step: total,
      pc: FAULT_PC,
      next: null,
      wrote: null,
    })
    hist.back()
    const before = hist.current
    expect({ step: before?.step, next: before?.next, wrote: before?.wrote }, 'the step before runs pc52 next').toEqual({
      step: (total ?? 0) - 1,
      next: FAULT_PC,
      wrote: 'r2',
    })
    hist.back()
    expect(hist.current?.next, 'and the step before that, pc51').toBe(FAULT_PC - 1)
  })
})
