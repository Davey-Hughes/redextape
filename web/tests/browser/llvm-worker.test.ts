import { afterEach, describe, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import init, { parseFlags } from '../../../pkg/redextape_wasm.js'
import { DEFAULT_ENCODING, EXAMPLES } from '../../src/examples'
import { DEFAULT_RXM_KEY, flagsLineForTm } from '../../src/flag-keys'
import type { RunReply, RunRequest } from '../../src/protocol'
import { REFUSAL, stub, TRAP } from './llvm-fixture'

/**
 * The session worker's LLVM IR requests (LLVM IR view design §6, *The worker*), heard from a real worker as
 * `clif-worker.test.ts` hears its CLIF pass: an `llvm-load` says where `pkg-llvm`'s load stands and builds nothing; an
 * `llvm` of the live generation is answered once, after the run's `result`, with the module, the writer's refusal or
 * a trap that says it is one; an `llvm` taken before the package is in is answered once it is; an `llvm` of a
 * generation no longer live is answered by nothing, and nor is one while the rxm leg cannot run.
 */

/**
 * `pkg-llvm`'s module and its wasm, the module asked for first. **ONE MATCH FOR EVERY PLAN**: a context's route for one
 * match lets its request go without asking a route for another (`vite.config.ts`'s `planFor`).
 */
const MATCH = 'pkg-llvm/redextape_llvm_wasm'

const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''
/** `clif-worker.test.ts`'s list, which the rxm leg declines, so `clifInput()` gives no input. */
const LIST = `[${Array.from({ length: 2048 }, (_, i) => i).join(', ')}]`

/** Each case's own bound, past every wait in it. */
const CASE_MS = 60_000
/** A wait's bound, under `CASE_MS`, so that a reply never heard is named rather than timed out by vitest. */
const WAIT_MS = 45_000

const compile = (src: string, gen = 1): RunRequest => ({
  kind: 'compile',
  gen,
  src,
  legs: [
    { view: 'rxm', flags: '' },
    { view: 'tm', flags: flagsLineForTm(DEFAULT_ENCODING, null) },
  ],
})
const load = (): RunRequest => ({ kind: 'llvm-load', gen: 1 })
const llvm = (gen = 1, key = DEFAULT_RXM_KEY, flags = ''): RunRequest => ({ kind: 'llvm', gen, key, flags })

type Reply<K extends RunReply['kind']> = Extract<RunReply, { kind: K }>
const ofKind = <K extends RunReply['kind']>(replies: readonly RunReply[], kind: K): Reply<K>[] =>
  replies.filter((r): r is Reply<K> => r.kind === kind)

/** A fresh session worker, every reply it posts, a wait on them that names what it waited for, and a flush. */
function listen() {
  const worker = new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' })
  const replies: RunReply[] = []
  const checks = new Set<() => void>()
  worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
    replies.push(e.data)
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
  return { worker, replies, wait, flush }
}

const answered =
  (gen = 1) =>
  (rs: readonly RunReply[]) =>
    rs.some((r) => r.kind === 'llvm' && r.gen === gen)
const compiled =
  (gen = 1) =>
  (rs: readonly RunReply[]) =>
    rs.some((r) => r.kind === 'compiled' && r.gen === gen)
const loadSaid = (rs: readonly RunReply[]) => rs.some((r) => r.kind === 'llvm-load' && r.state !== 'loading')

describe('the LLVM IR requests', () => {
  // A CASE THAT FAILS BEFORE ITS WORKER LOADS LEAVES ITS STUB OR ITS ABORT, which would answer or abort the next load,
  // another file's too.
  afterEach(async () => {
    await commands.stubRequest(MATCH, null)
    await commands.failRequests(MATCH, 0)
  })

  it(
    'answers an llvm taken before the package is in once it is, after the run’s result, with the module',
    async () => {
      const s = listen()
      try {
        s.worker.postMessage(compile(FACT))
        await s.wait('the compile', compiled())
        s.worker.postMessage(llvm())
        await s.wait('the llvm answer', answered())
        await s.flush()
        const [reply, ...more] = ofKind(s.replies, 'llvm')
        expect(more, 'one answer').toEqual([])
        expect(reply?.ir?.lines.length ?? 0, 'lines').toBeGreaterThan(0)
        expect(
          reply?.ir?.lines.some((l) => l.pc !== null),
          'a line of an rxm instruction',
        ).toBe(true)
        expect(reply?.trapped).toBe(false)
        expect(ofKind(s.replies, 'llvm-load').map((r) => r.state)).toEqual(['loading', 'ready'])
        const at = (heard: (r: RunReply) => boolean): number => s.replies.findIndex(heard)
        const result = at((r) => r.kind === 'result')
        expect(result, 'the run’s result').toBeGreaterThanOrEqual(0)
        expect(
          at((r) => r.kind === 'llvm'),
          'the answer after the result',
        ).toBeGreaterThan(result)
        expect(
          at((r) => r.kind === 'llvm'),
          'the answer after the load',
        ).toBeGreaterThan(at((r) => r.kind === 'llvm-load' && r.state === 'ready'))
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'answers no llvm of a generation a recompile replaced, and the live one’s',
    async () => {
      const s = listen()
      try {
        s.worker.postMessage(compile(FACT, 1))
        s.worker.postMessage(load())
        await s.wait('the load', loadSaid)
        s.worker.postMessage(compile(FACT, 2))
        await s.wait('generation 2’s compile', compiled(2))
        s.worker.postMessage(llvm(1))
        s.worker.postMessage(llvm(2))
        await s.wait('generation 2’s answer', answered(2))
        await s.flush(2)
        expect(ofKind(s.replies, 'llvm').map((r) => r.gen)).toEqual([2])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'answers neither a module nor a refusal while the rxm leg cannot run',
    async () => {
      const s = listen()
      try {
        s.worker.postMessage(compile(LIST))
        s.worker.postMessage(load())
        await s.wait('the compile', compiled())
        const compile1 = ofKind(s.replies, 'compiled')[0]
        expect(compile1?.statuses[DEFAULT_RXM_KEY]?.reason ?? '', 'precondition: the rxm leg cannot run').not.toBe('')
        await s.wait('the load', loadSaid)
        await s.wait('the run’s result', (rs) => rs.some((r) => r.kind === 'result'))
        // **FLUSHED BY A SECOND `llvm-load`, NOT BY `flush`**: the λ leg declines this list too, so no tree would come.
        // With the run's result posted and the package in, nothing the worker waits on for an `llvm` is still to
        // come, so it is done with the request before it takes the load after it. Each says `ready` once, and an
        // answer would lie between the two.
        const before = s.replies.length
        s.worker.postMessage(llvm())
        s.worker.postMessage(load())
        await s.wait('the load after the llvm', (rs) => ofKind(rs.slice(before), 'llvm-load').length >= 2)
        expect(
          s.replies.slice(before).map((r) => r.kind),
          'what the llvm and the load after it were answered with',
        ).toEqual(['llvm-load', 'llvm-load'])
        expect(ofKind(s.replies, 'llvm'), 'no answer').toEqual([])
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'answers a declined standalone llvm request with the rxm decline reason',
    async () => {
      await init()
      const parsed = parseFlags('llvm', '-O2') as { ok: boolean; rxm_key?: string }
      if (!parsed.ok || typeof parsed.rxm_key !== 'string') throw new Error('expected valid -O2 llvm flags')
      const o2Key = parsed.rxm_key
      const s = listen()
      try {
        s.worker.postMessage(compile(LIST))
        s.worker.postMessage(load())
        await s.wait('the compile', compiled())
        await s.wait('the load', loadSaid)
        await s.wait('the run’s result', (rs) => rs.some((r) => r.kind === 'result'))
        s.worker.postMessage(llvm(1, o2Key, '-O2'))
        await s.wait('the declined llvm answer', answered(1))
        const [reply] = ofKind(s.replies, 'llvm')
        expect(reply?.key).toBe(o2Key)
        expect(reply?.ir).toBeNull()
        expect(reply?.trapped).toBe(false)
        expect(reply?.error).toBe("the program nests deeper than the rxm lowering's 580 levels")
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'answers a refusal with the writer’s sentence',
    async () => {
      await commands.stubRequest(MATCH, stub(JSON.stringify(REFUSAL)))
      const s = listen()
      try {
        s.worker.postMessage(compile(FACT))
        s.worker.postMessage(load())
        await s.wait('the compile', compiled())
        s.worker.postMessage(llvm())
        await s.wait('the llvm answer', answered())
        const reply = ofKind(s.replies, 'llvm')[0]
        expect(reply?.ir).toBeNull()
        expect(reply?.trapped).toBe(false)
        expect(reply?.error).toBe(REFUSAL)
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'answers a trap as a trap, not as the writer’s refusal, and goes on',
    async () => {
      await commands.stubRequest(MATCH, stub(TRAP))
      const s = listen()
      try {
        s.worker.postMessage(compile(FACT))
        s.worker.postMessage(load())
        await s.wait('the compile', compiled())
        s.worker.postMessage(llvm())
        await s.wait('the llvm answer', answered())
        await s.flush()
        const reply = ofKind(s.replies, 'llvm')[0]
        expect(reply?.ir).toBeNull()
        expect(reply?.trapped, 'the answer says it trapped').toBe(true)
        expect(reply?.error).toBe('unreachable')
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'says a failed load, answers nothing for an llvm whose load failed, and loads on a retry',
    async () => {
      await commands.failRequests(MATCH, 1)
      const s = listen()
      try {
        s.worker.postMessage(compile(FACT))
        await s.wait('the compile', compiled())
        s.worker.postMessage(llvm())
        await s.wait('the failed load', loadSaid)
        await s.flush()
        const said = ofKind(s.replies, 'llvm-load')
        expect(said.map((r) => r.state)).toEqual(['loading', 'failed'])
        expect(said[1]?.error ?? '', 'the failure says why').not.toBe('')
        expect(ofKind(s.replies, 'llvm'), 'no answer').toEqual([])
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
        s.worker.postMessage(load())
        await s.wait('the second load', (rs) => ofKind(rs, 'llvm-load').some((r) => r.state === 'ready'))
        expect(ofKind(s.replies, 'llvm-load').map((r) => r.state)).toEqual(['loading', 'failed', 'loading', 'ready'])
        s.worker.postMessage(llvm())
        await s.wait('the llvm answer', answered())
        expect(ofKind(s.replies, 'llvm')[0]?.ir?.lines.length ?? 0).toBeGreaterThan(0)
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'cancels an in-flight llvm request when drop-leg arrives during package load',
    async () => {
      await init()
      const parsed = parseFlags('llvm', '-O2') as { ok: boolean; rxm_key?: string }
      if (!parsed.ok || typeof parsed.rxm_key !== 'string') throw new Error('expected valid -O2 llvm flags')
      const o2Key = parsed.rxm_key
      await commands.holdRequests(MATCH)
      const s = listen()
      try {
        try {
          s.worker.postMessage(compile(FACT))
          await s.wait('the compile and result', (rs) => rs.some((r) => r.kind === 'result'))
          s.worker.postMessage(llvm(1, o2Key, '-O2'))
          await s.wait('llvm-load loading', (rs) => rs.some((r) => r.kind === 'llvm-load' && r.state === 'loading'))
          s.worker.postMessage({ kind: 'drop-leg', gen: 1, key: `llvm:${o2Key}` } satisfies RunRequest)
        } finally {
          await commands.releaseRequests()
        }
        await s.wait('llvm-load ready', (rs) => rs.some((r) => r.kind === 'llvm-load' && r.state === 'ready'))
        await s.flush()
        expect(ofKind(s.replies, 'llvm'), 'dropped in-flight llvm must not reply').toEqual([])
        expect(ofKind(s.replies, 'worker-error')).toEqual([])

        // A later request for the same key still succeeds after cancellation.
        s.worker.postMessage(llvm(1, o2Key, '-O2'))
        await s.wait('follow-up llvm answer', answered(1))
        const [reply] = ofKind(s.replies, 'llvm')
        expect(reply?.key).toBe(o2Key)
        expect(reply?.ir?.lines.length ?? 0).toBeGreaterThan(0)
        expect(reply?.rxmOwner?.length ?? 0).toBeGreaterThan(0)
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )
})
