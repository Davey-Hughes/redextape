import { afterEach, describe, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import { DEFAULT_ENCODING, EXAMPLES } from '../../src/examples'
import { DEFAULT_LLVM_KEY, DEFAULT_RXM_KEY, flagsLineForTm, type LegKey } from '../../src/flag-keys'
import { type RunReply, type RunRequest, STEPPER_ABSENT } from '../../src/protocol'
import type { LlvmState } from '../../src/types'
import { LOOP_SHORT, THROWN } from './clif-fixture'
import { LLVM_MATCH, REFUSAL, type StepperSaid, stepping, stub, TRAP } from './llvm-fixture'

/**
 * The session worker's llvm leg, heard from a real worker as `clif-worker.test.ts` hears its CLIF leg: an `llvm-load`
 * says where `pkg-llvm`'s load stands and builds nothing; a leg wanted by a compile, or asked for after one, posts its
 * module, then its frames from step 0, then a `result` that names it; one whose program the rxm run declines, whose
 * writer refuses or whose package traps says why; one of a generation no longer live, or dropped as the package
 * loads, posts nothing.
 */

const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''
/** `clif-worker.test.ts`'s list, which the rxm leg declines, so `clifInput()` gives no input. */
const LIST = `[${Array.from({ length: 2048 }, (_, i) => i).join(', ')}]`

/** `llvm-exports.test.ts`'s loop, whose run a cap of a few steps pauses: the runtime counts a loop's turns. */
const TEN = 'let mut i = 0; let mut acc = 0; while i < 10 { acc = acc + i; i = i + 1; } acc'

/** Each case's own bound, past every wait in it. */
const CASE_MS = 60_000
/** A wait's bound, under `CASE_MS`, so that a reply never heard is named rather than timed out by vitest. */
const WAIT_MS = 45_000

/** `llvm -O2`'s run, whose rxm run no other view of these compiles wants. */
const O2_KEY = 'llvm:7ff'

const compile = (src: string, gen = 1, llvm = false): RunRequest => ({
  kind: 'compile',
  gen,
  src,
  legs: [
    { view: 'rxm', flags: '' },
    { view: 'tm', flags: flagsLineForTm(DEFAULT_ENCODING, null) },
    ...(llvm ? [{ view: 'llvm', flags: '' } as const] : []),
  ],
})
const load = (): RunRequest => ({ kind: 'llvm-load', gen: 1 })
const ensure = (gen = 1, flags = '', epoch = 0): RunRequest => ({
  kind: 'ensure-leg',
  gen,
  want: { view: 'llvm', flags },
  epoch,
})

type Reply<K extends RunReply['kind']> = Extract<RunReply, { kind: K }>
const ofKind = <K extends RunReply['kind']>(replies: readonly RunReply[], kind: K): Reply<K>[] =>
  replies.filter((r): r is Reply<K> => r.kind === kind)

const isSaid = (data: RunReply | StepperSaid): data is StepperSaid =>
  data.kind === 'stepper-built' || data.kind === 'stepper-freed'

/**
 * A fresh session worker, every reply it posts, what the steppers of `stepping`'s say, a wait on the replies that names
 * what it waited for, and a flush.
 */
function listen() {
  const worker = new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' })
  const replies: RunReply[] = []
  const said: StepperSaid[] = []
  const checks = new Set<() => void>()
  worker.addEventListener('message', (e: MessageEvent<RunReply | StepperSaid>) => {
    const { data } = e
    if (isSaid(data)) {
      said.push(data)
      return
    }
    replies.push(data)
    for (const check of [...checks]) check()
  })
  const wait = (what: string, heard: (replies: readonly RunReply[]) => boolean): Promise<void> =>
    new Promise((resolve, reject) => {
      const settle = (error: Error | null): void => {
        checks.delete(check)
        clearTimeout(timer)
        if (error === null) resolve()
        else reject(error)
      }
      const check = (): void => {
        const failed = replies.find((r) => r.kind === 'worker-error')
        if (failed !== undefined) settle(new Error(`${what}: the worker failed: ${JSON.stringify(failed)}`))
        else if (heard(replies)) settle(null)
      }
      const timer = setTimeout(() => {
        settle(new Error(`${what}: not heard in ${WAIT_MS} ms; heard ${replies.map((r) => r.kind).join(', ')}`))
      }, WAIT_MS)
      checks.add(check)
      check()
    })
  /**
   * Every reply posted before the worker took this: a `lambda-tree` of `gen`, which it answers at once **WHERE THE λ
   * LEG RUNS**; a program that leg declines is asked for no tree, and a flush of it would wait for nothing.
   */
  const flush = async (gen = 1): Promise<void> => {
    const before = replies.length
    worker.postMessage({ kind: 'lambda-tree', gen, step: 0, budget: 1 } satisfies RunRequest)
    await wait('the flush', (rs) => rs.slice(before).some((r) => r.kind === 'lambda-tree'))
  }
  /** The steppers built or freed so far, by number, in order. */
  const steppers = (kind: StepperSaid['kind']): number[] => said.flatMap((s) => (s.kind === kind ? [s.id] : []))
  return { worker, replies, wait, flush, steppers }
}

const listed =
  (gen = 1) =>
  (rs: readonly RunReply[]) =>
    rs.some((r) => r.kind === 'llvm-listing' && r.gen === gen)
/** Every frame of `key`'s run under `epoch`, in the order they came. */
const framesOf = (rs: readonly RunReply[], key: LegKey, epoch = 0): LlvmState[] =>
  rs.flatMap((r) => (r.kind === 'frames' && r.leg === 'llvm' && r.key === key && r.epoch === epoch ? r.frames : []))
/** Whether `key`'s run under `epoch` has been recorded to its end, and a `result` come since. */
const recorded =
  (key: LegKey = DEFAULT_LLVM_KEY, epoch = 0) =>
  (rs: readonly RunReply[]): boolean => {
    const end = rs.findIndex((r) => r.kind === 'frames' && r.key === key && r.epoch === epoch && r.done !== null)
    return end >= 0 && rs.slice(end).some((r) => r.kind === 'result')
  }
const compiled =
  (gen = 1) =>
  (rs: readonly RunReply[]) =>
    rs.some((r) => r.kind === 'compiled' && r.gen === gen)
/** The `llvm-listing`s that say why the leg has no module. */
const refusals = (rs: readonly RunReply[]) => ofKind(rs, 'llvm-listing').filter((r) => r.program === null)
const loadSaid = (rs: readonly RunReply[]) => rs.some((r) => r.kind === 'llvm-load' && r.state !== 'loading')

describe('the llvm leg', () => {
  // A CASE THAT FAILS BEFORE ITS WORKER LOADS LEAVES ITS STUB OR ITS ABORT, which would answer or abort the next load,
  // another file's too.
  afterEach(async () => {
    await commands.stubRequest(LLVM_MATCH, null)
    await commands.failRequests(LLVM_MATCH, 0)
  })

  it(
    'records a leg wanted at the compile after its own module, from step 0 to the run’s value',
    async () => {
      const s = listen()
      try {
        s.worker.postMessage(compile(FACT, 1, true))
        await s.wait('the llvm run and its result', recorded())
        const [reply, ...more] = ofKind(s.replies, 'llvm-listing')
        expect(more, 'one module').toEqual([])
        expect(reply).toMatchObject({ key: DEFAULT_LLVM_KEY, gen: 1, epoch: 0, error: null })
        const lines = reply?.program?.listing.lines ?? []
        const frames = framesOf(s.replies, DEFAULT_LLVM_KEY)
        expect(frames.map((f) => f.step)).toEqual(frames.map((_, i) => i))
        expect(frames.length, 'precondition: a run of some length').toBeGreaterThan(100)
        expect(
          frames.every((f) => lines[f.at]?.pc === f.pc),
          'each frame names a line of the module and its rxm instruction',
        ).toBe(true)
        expect(frames.at(-1)?.next, 'the end').toBeNull()
        const [settled] = ofKind(
          s.replies.slice(s.replies.findIndex((r) => r.kind === 'frames' && r.leg === 'llvm' && r.done !== null)),
          'result',
        )
        expect(settled?.legs[DEFAULT_LLVM_KEY]?.value).toEqual({ Value: { text: '24' } })
        expect(settled?.legs[DEFAULT_LLVM_KEY]?.value, 'the rxm run’s value').toEqual(
          settled?.legs[DEFAULT_RXM_KEY]?.value,
        )
        expect(ofKind(s.replies, 'llvm-load').map((r) => r.state)).toEqual(['loading', 'ready'])
        const at = (heard: (r: RunReply) => boolean): number => s.replies.findIndex(heard)
        const [first] = ofKind(s.replies, 'result')
        expect(first?.legs[DEFAULT_LLVM_KEY], 'the build’s result, before the leg records').toEqual(STEPPER_ABSENT)
        const listing = at((r) => r.kind === 'llvm-listing')
        expect(listing, 'the module after that result').toBeGreaterThan(at((r) => r.kind === 'result'))
        expect(
          at((r) => r.kind === 'frames' && r.leg === 'llvm'),
          'the frames after the module',
        ).toBeGreaterThan(listing)
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'records a leg asked for after the compile, and again from step 0 under the epoch of a rewind',
    async () => {
      const s = listen()
      try {
        s.worker.postMessage(compile(FACT))
        await s.wait('the compile', compiled())
        s.worker.postMessage(ensure())
        await s.wait('the llvm run', recorded())
        s.worker.postMessage({ kind: 'rewind', gen: 1, key: DEFAULT_LLVM_KEY, epoch: 1 } satisfies RunRequest)
        await s.wait('the run again', recorded(DEFAULT_LLVM_KEY, 1))
        expect(framesOf(s.replies, DEFAULT_LLVM_KEY, 1)).toEqual(framesOf(s.replies, DEFAULT_LLVM_KEY))
        expect(ofKind(s.replies, 'llvm-listing'), 'the module is not sent again').toHaveLength(1)
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'records no leg of a generation a recompile replaced, and the live one’s',
    async () => {
      const s = listen()
      try {
        s.worker.postMessage(compile(FACT, 1))
        s.worker.postMessage(load())
        await s.wait('the load', loadSaid)
        s.worker.postMessage(compile(FACT, 2))
        await s.wait('generation 2’s compile', compiled(2))
        s.worker.postMessage(ensure(1))
        s.worker.postMessage(ensure(2))
        await s.wait('generation 2’s module', listed(2))
        await s.flush(2)
        expect(ofKind(s.replies, 'llvm-listing').map((r) => r.gen)).toEqual([2])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it.each([
    ['', DEFAULT_LLVM_KEY],
    ['-O2', O2_KEY],
  ])(
    'says why a program the rxm run declines has no module, asked for with the line “%s”',
    async (flags, key) => {
      const s = listen()
      try {
        s.worker.postMessage(compile(LIST))
        await s.wait('the run’s result', (rs) => rs.some((r) => r.kind === 'result'))
        s.worker.postMessage(ensure(1, flags))
        await s.wait('the answer', listed())
        const [reply] = ofKind(s.replies, 'llvm-listing')
        expect(reply).toMatchObject({
          key,
          program: null,
          error: "the program nests deeper than the rxm lowering's 580 levels",
          trapped: null,
        })
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it.each([
    ['the writer’s refusal in its words', JSON.stringify(REFUSAL), REFUSAL, null],
    ['a trap for one', TRAP, 'RuntimeError: unreachable', 'writing'],
  ])(
    'says %s, and goes on',
    async (_, thrown, said, trapped) => {
      await commands.stubRequest(LLVM_MATCH, stub(thrown))
      const s = listen()
      try {
        s.worker.postMessage(compile(FACT, 1, true))
        await s.wait('the answer', listed())
        await s.flush()
        expect(ofKind(s.replies, 'llvm-listing')[0]).toMatchObject({ program: null, error: said, trapped })
        expect(framesOf(s.replies, DEFAULT_LLVM_KEY)).toEqual([])
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'says a failed load, records nothing for a leg whose load failed, and records it on the next ask',
    async () => {
      await commands.failRequests(LLVM_MATCH, 1)
      const s = listen()
      try {
        s.worker.postMessage(compile(FACT, 1, true))
        await s.wait('the failed load', loadSaid)
        await s.flush()
        const said = ofKind(s.replies, 'llvm-load')
        expect(said.map((r) => r.state)).toEqual(['loading', 'failed'])
        expect(said[1]?.error ?? '', 'the failure says why').not.toBe('')
        expect(ofKind(s.replies, 'llvm-listing'), 'no module').toEqual([])
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
        s.worker.postMessage(ensure(1, '', 1))
        await s.wait('the llvm run', recorded(DEFAULT_LLVM_KEY, 1))
        expect(ofKind(s.replies, 'llvm-load').map((r) => r.state)).toEqual(['loading', 'failed', 'loading', 'ready'])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'records nothing for a leg dropped while the package loads, and records it when it is asked for again',
    async () => {
      await commands.holdRequests(LLVM_MATCH)
      const s = listen()
      try {
        try {
          s.worker.postMessage(compile(FACT))
          await s.wait('the compile and result', (rs) => rs.some((r) => r.kind === 'result'))
          s.worker.postMessage(ensure(1, '-O2'))
          await s.wait('llvm-load loading', (rs) => rs.some((r) => r.kind === 'llvm-load' && r.state === 'loading'))
          s.worker.postMessage({ kind: 'drop-leg', gen: 1, key: O2_KEY } satisfies RunRequest)
        } finally {
          await commands.releaseRequests()
        }
        await s.wait('llvm-load ready', (rs) => rs.some((r) => r.kind === 'llvm-load' && r.state === 'ready'))
        await s.flush()
        expect(ofKind(s.replies, 'llvm-listing'), 'nothing for the leg dropped').toEqual([])

        s.worker.postMessage(ensure(1, '-O2'))
        await s.wait('the leg asked for again', recorded(O2_KEY))
        const [reply] = ofKind(s.replies, 'llvm-listing')
        expect(reply?.key).toBe(O2_KEY)
        expect(reply?.rxmOwner?.length ?? 0, 'with what its rxm run owns').toBeGreaterThan(0)
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  /**
   * **A STEPPER THAT THROWS COSTS THE PROGRAM ITS LLVM LEG ALONE**, wherever the worker calls it: as its module is read,
   * in one of the engine's chunks, at a `continue` and at a rewind. `wait` rejects on a `worker-error`, and only a live
   * session answers the flush and the rewind of the rxm leg, whose `result` then names every other run as before.
   */
  it.each<{
    readonly what: string
    readonly src?: string
    readonly how: Parameters<typeof stepping>[0]
    readonly ask?: RunRequest
    readonly epoch?: number
    readonly frames: boolean
  }>([
    { what: 'its module is read', how: { throws: ['program', 0] }, frames: false },
    { what: 'its first fill is part recorded', how: { throws: ['step', 300] }, frames: true },
    {
      what: 'its cap is raised for a continue',
      src: TEN,
      how: { throws: ['raiseCap', 0], cap: 5 },
      ask: { kind: 'extend', gen: 1, key: DEFAULT_LLVM_KEY, epoch: 0 },
      frames: true,
    },
    {
      what: 'it is taken back to step 0',
      how: { throws: ['rewind', 0] },
      ask: { kind: 'rewind', gen: 1, key: DEFAULT_LLVM_KEY, epoch: 1 },
      epoch: 1,
      frames: true,
    },
  ])(
    'says a stepper threw as $what, frees it once, and keeps the other legs',
    async ({ src = FACT, how, ask, epoch = 0, frames }) => {
      await commands.stubRequest(LLVM_MATCH, stepping(how))
      const s = listen()
      try {
        s.worker.postMessage(compile(src, 1, true))
        if (ask !== undefined) {
          await s.wait('the llvm run', recorded())
          expect(refusals(s.replies), 'precondition: nothing thrown yet').toEqual([])
          const end = ofKind(s.replies, 'frames').find((r) => r.leg === 'llvm' && r.done !== null)?.done
          expect(end, 'precondition: capped where it is to be').toBe(how.cap === undefined ? 'ended' : 'capped')
          s.worker.postMessage(ask)
        }
        await s.wait('the leg to say why', (rs) => refusals(rs).length > 0)
        await s.flush()
        expect(refusals(s.replies)).toEqual([
          {
            kind: 'llvm-listing',
            key: DEFAULT_LLVM_KEY,
            gen: 1,
            epoch,
            program: null,
            error: THROWN,
            // ONCE ITS MODULE HAS COME a throw stops the run, and before that the writing.
            trapped: frames ? 'running' : 'writing',
            // WITH WHAT ITS RXM RUN OWNS where no module has brought it.
            ...(frames ? {} : { rxmOwner: expect.any(Int32Array) }),
          },
        ])
        expect(framesOf(s.replies, DEFAULT_LLVM_KEY).length > 0, 'the run was on the page').toBe(frames)
        expect(s.steppers('stepper-freed')).toEqual([0])

        const [first] = ofKind(s.replies, 'result')
        const mark = s.replies.length
        s.worker.postMessage({ kind: 'rewind', gen: 1, key: DEFAULT_RXM_KEY, epoch: 1 } satisfies RunRequest)
        await s.wait('a result after it', (rs) => rs.slice(mark).some((r) => r.kind === 'result'))
        const legs = ofKind(s.replies.slice(mark), 'result')[0]?.legs
        expect(legs?.[DEFAULT_RXM_KEY]?.status.available, 'precondition: the rxm run’s part').toBe(true)
        expect(legs).toEqual({ ...first?.legs, [DEFAULT_LLVM_KEY]: STEPPER_ABSENT })

        s.worker.postMessage(compile(FACT, 2))
        await s.wait('the next compile', compiled(2))
        await s.flush(2)
        expect(s.steppers('stepper-freed'), 'and is not freed again with the session').toEqual([0])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'frees a stepper once, as its leg is asked for again or dropped and as a recompile replaces its session',
    async () => {
      await commands.stubRequest(LLVM_MATCH, stepping({}))
      const s = listen()
      try {
        s.worker.postMessage(compile(FACT, 1, true))
        await s.wait('the llvm run', recorded())
        s.worker.postMessage(ensure(1, '', 1))
        await s.wait('the run asked for again', recorded(DEFAULT_LLVM_KEY, 1))
        expect(s.steppers('stepper-freed'), 'asked for again').toEqual([0])
        s.worker.postMessage({ kind: 'drop-leg', gen: 1, key: DEFAULT_LLVM_KEY } satisfies RunRequest)
        await s.flush()
        expect(s.steppers('stepper-freed'), 'dropped').toEqual([0, 1])
        s.worker.postMessage(ensure(1, '', 2))
        await s.wait('the run after the drop', recorded(DEFAULT_LLVM_KEY, 2))
        s.worker.postMessage(compile(FACT, 2, true))
        await s.wait('generation 2’s module', listed(2))
        await s.flush(2)
        expect(s.steppers('stepper-freed'), 'recompiled').toEqual([0, 1, 2])
        expect(s.steppers('stepper-built')).toEqual([0, 1, 2, 3])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  /**
   * With no head posted, a leg pauses at its high mark past step 0, which this budget puts well short of the setup's
   * end. **A LEG THAT STOOD STILL OVER TEN FLUSHES HAS PAUSED**: one that records on posts frames between them.
   */
  it(
    'records a setup longer than its marks to its end, and pauses after it',
    async () => {
      const setup = 3_000
      await commands.stubRequest(LLVM_MATCH, stepping({ setup }))
      const s = listen()
      try {
        s.worker.postMessage(compile(LOOP_SHORT))
        await s.wait('the compile', compiled())
        s.worker.postMessage({ ...ensure(), budget: 2 ** 16 } as RunRequest)
        await s.wait('the first frame after the setup', (rs) =>
          framesOf(rs, DEFAULT_LLVM_KEY).some((f) => f.step === setup),
        )
        await s.flush()
        await s.flush()
        const paused = framesOf(s.replies, DEFAULT_LLVM_KEY).at(-1)
        expect(paused?.next, 'precondition: short of the run’s end').not.toBeNull()
        for (let i = 0; i < 10; i += 1) await s.flush()
        const frames = framesOf(s.replies, DEFAULT_LLVM_KEY)
        expect(frames.at(-1)?.step, 'the leg stands still once out of it').toBe(paused?.step)
        expect(frames.at(-1)?.step ?? 0, 'a few chunks past the setup').toBeLessThan(setup + 1_000)
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )
})
