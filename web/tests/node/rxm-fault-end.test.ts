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
 * **A RUN THAT ENDS IN AN RXM FAULT ENDS ON A FRAME THAT CALLS NOTHING NEXT**, on the real `pkg/`. The faulting
 * instruction does not complete, so the failed step counts no step and moves no `pc`: the frame read after the step
 * before still names that instruction as the one about to run, and only a frame read after the failed step says the
 * run is over. `bad` takes the tail of an empty list at pc52, its second `tail`, after pc51's.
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
  it('reads the same step and pc after its failed step, and nothing next only then', () => {
    const s = compiled()
    expect(status(s).available, 'precondition: the rxm leg runs').toBe(true)
    let before = state(s)
    while (s.stepRxm()) before = state(s)
    const after = state(s)
    expect(status(s).run, 'precondition: the run ended').toBe('Ended')
    expect({ step: before.step, pc: before.pc, next: before.next }).toEqual({
      step: status(s).total_steps,
      pc: FAULT_PC,
      next: FAULT_PC,
    })
    expect({ step: after.step, pc: after.pc, next: after.next }).toEqual({
      step: before.step,
      pc: FAULT_PC,
      next: null,
    })
  })

  /**
   * The worker's rxm leg over the real session, recorded by `Streams` through a host that keeps its posts, and each
   * post pushed into a `History` as the page's `frames` arm does, after `compiled`'s step-0 frame. **THE LEG IS THE
   * WORKER'S, WRITTEN OUT AGAIN**, since `session-worker.ts` runs only as a worker: its `endFrame` is what makes the
   * ring's newest frame the end's. **SO IS THE PAGE'S ARM**, its push of each frame and its `replaceNewest`: this case
   * holds the leg on the real cursor, and `replies.test.ts` holds the arm itself, `createReplies` over a stand-in
   * session, which this file does not build again.
   */
  it('ends on a frame with nothing next, at the run’s last step, which reaches the page once', async () => {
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
      endFrame: (x) => x.rxmState(RXM_WINDOW) as RxmState,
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
    expect(hist.oldestStep, 'precondition: the ring kept the whole run').toBe(0)
    const total = status(s).total_steps
    console.log(`the faulting run's rxm leg: ${total} steps, ${hist.length} frames`)
    hist.seek(hist.length - 1)
    const newest = hist.current
    expect({ newestStep: hist.newestStep, length: hist.length }).toEqual({
      newestStep: total,
      length: (total ?? 0) + 1,
    })
    expect({ step: newest?.step, pc: newest?.pc, next: newest?.next }).toEqual({
      step: total,
      pc: FAULT_PC,
      next: null,
    })
    hist.back()
    expect(hist.current?.next, 'the step before the end runs pc51 next').toBe(FAULT_PC - 1)
  })
})
