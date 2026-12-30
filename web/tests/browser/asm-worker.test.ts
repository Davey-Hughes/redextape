import { afterEach, describe, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import type { AsmConfig } from '../../src/asm-view'
import { defaultAsmKey, legOfKey } from '../../src/flag-keys'
import { DEFAULT_SETTINGS } from '../../src/program-store'
import {
  type Leg,
  type LegResult,
  type ResultLegs,
  type RunReply,
  type RunRequest,
  STEPPER_ABSENT,
} from '../../src/protocol'
import { lineFromSettings } from '../../src/view-flags'

const partOf = <K extends Leg>(legs: ResultLegs | undefined, leg: K): LegResult[K] | undefined => {
  if (legs === undefined) return undefined
  const key = Object.keys(legs).find((k) => legOfKey(k) === leg)
  return key === undefined ? undefined : (legs[key] as LegResult[K])
}

import {
  asmChunks,
  asmFillEnd,
  asmReq,
  BLINK_JS_WATCH,
  BLINK_MATCH,
  CASE_MS,
  chunksOf,
  compileReq,
  doneOf,
  FACT,
  LIST_DECLINED,
  LOOP,
  listenAsmWorker,
  MC_ARM64_MATCH,
  MC_X86_WATCH,
  ofKind,
  SUM_TO,
  settled,
  watchedUrls,
} from './asm-fixture'

const X86_BUILT: AsmConfig = { emitter: 'clif', target: 'x86-64', listing: 'as-built' }
const X86_OPT: AsmConfig = { emitter: 'clif', target: 'x86-64', listing: 'optimized' }
const ARM64_BUILT: AsmConfig = { emitter: 'clif', target: 'arm64', listing: 'as-built' }
const X86_BUILT_KEY = defaultAsmKey(X86_BUILT)
const X86_OPT_KEY = defaultAsmKey(X86_OPT)
const ARM64_BUILT_KEY = defaultAsmKey(ARM64_BUILT)
const CAPPED_LOOP = 'let mut n = 2200; while n > 0 { n = n - 1; } n'

const postAll = (s: { worker: Worker }, reqs: readonly RunRequest[]): void => {
  for (const r of reqs) s.worker.postMessage(r)
}

afterEach(async () => {
  await commands.failRequests(BLINK_JS_WATCH, 0)
  await commands.stubRequest(MC_X86_WATCH, null)
})

describe('session-worker asm recording and Blink loading', () => {
  it(
    'loads nothing for asm when compiled with asm: null',
    async () => {
      await commands.watchRequests('start', '')
      const s = listenAsmWorker()
      try {
        s.worker.postMessage(compileReq(SUM_TO, null))
        await s.wait('build result', (rs) => settled(rs))
        await s.flush()

        const [compiled] = ofKind(s.replies, 'compiled')
        expect(compiled?.statuses[X86_BUILT_KEY]).toBeUndefined()
        expect(compiled?.first[X86_BUILT_KEY]).toBeUndefined()
        expect(ofKind(s.replies, 'asm-load')).toEqual([])
        expect(ofKind(s.replies, 'asm-listing')).toEqual([])
        expect(chunksOf(s.replies, 'asm')).toEqual([])

        const urls = await watchedUrls('')
        expect(urls.filter((u) => BLINK_MATCH.test(u))).toEqual([])
        expect(urls.filter((u) => MC_ARM64_MATCH.test(u))).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'loads x86-64 + Blink, posts executable listing, steps to ended, and matches rxm value',
    async () => {
      const s = listenAsmWorker()
      try {
        s.worker.postMessage(compileReq(SUM_TO, X86_BUILT))
        await s.wait('asm end and result', (rs) => {
          const end = doneOf(rs, 'asm')
          if (end === undefined) return false
          const endIdx = rs.findIndex((r) => r.kind === 'frames' && r.leg === 'asm' && r.done !== null)
          return rs.slice(endIdx).some((r) => r.kind === 'result')
        })
        await s.flush()

        const [compiled] = ofKind(s.replies, 'compiled')
        expect(compiled?.statuses[X86_BUILT_KEY]?.available).toBe(true)

        const loads = ofKind(s.replies, 'asm-load')
        expect(loads).toEqual([
          { kind: 'asm-load', target: 'x86-64', state: 'loading' },
          { kind: 'asm-load', target: 'x86-64', state: 'ready' },
        ])

        const [listing] = ofKind(s.replies, 'asm-listing')
        expect(listing?.executable).toBe(true)
        expect(listing?.error).toBeNull()
        expect(listing?.listing?.target).toBe('x86-64')
        expect(listing?.listing?.rows.length ?? 0).toBeGreaterThan(0)

        const chunks = asmChunks(s.replies, 0)
        expect(chunks.length).toBeGreaterThan(0)
        expect(chunks.at(-1)?.done).toBe('ended')
        const steps = chunks.flatMap((c) => c.frames.map((f) => f.step))
        expect(steps).toEqual(Array.from({ length: steps.length }, (_, i) => i))
        expect(chunks.at(-1)?.frames.at(-1)?.returned).toEqual({ Value: { text: '15' } })

        const firstResult = s.replies.findIndex((r) => r.kind === 'result')
        const listingIdx = s.replies.findIndex((r) => r.kind === 'asm-listing')
        expect(firstResult).toBeGreaterThanOrEqual(0)
        expect(firstResult).toBeLessThan(listingIdx)

        const finalResult = ofKind(s.replies, 'result').at(-1)
        expect(partOf(finalResult?.legs, 'asm')?.value).toEqual(partOf(finalResult?.legs, 'rxm')?.value)
        expect(partOf(finalResult?.legs, 'asm')?.value).toEqual({ Value: { text: '15' } })
        expect(partOf(finalResult?.legs, 'asm')?.status).toMatchObject({
          available: true,
          run: 'Ended',
          total_steps: steps.at(-1),
        })
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'never fetches Blink on arm64 asm-load or arm64 compile (Review Focus #1)',
    async () => {
      await commands.watchRequests('start', '')
      const s = listenAsmWorker()
      try {
        s.worker.postMessage({ kind: 'asm-load', target: 'arm64' } satisfies RunRequest)
        await s.wait('arm64 asm-load', (rs) =>
          rs.some((r) => r.kind === 'asm-load' && r.target === 'arm64' && r.state !== 'loading'),
        )
        expect(ofKind(s.replies, 'asm-load').at(-1)).toEqual({ kind: 'asm-load', target: 'arm64', state: 'ready' })
        s.worker.postMessage(compileReq(SUM_TO, ARM64_BUILT))
        await s.wait('arm64 asm-listing', (rs) => rs.some((r) => r.kind === 'asm-listing'))
        await s.flush()

        const urls = await watchedUrls('')
        expect(urls.some((u) => MC_ARM64_MATCH.test(u))).toBe(true)
        expect(urls.filter((u) => BLINK_MATCH.test(u))).toEqual([])

        const [compiled] = ofKind(s.replies, 'compiled')
        expect(compiled?.statuses[ARM64_BUILT_KEY]?.available).toBe(false)
        const [listing] = ofKind(s.replies, 'asm-listing')
        expect(listing?.executable).toBe(false)
        expect(listing?.error).toBeNull()
        expect(listing?.listing?.target).toBe('arm64')
        expect(listing?.listing?.rows.length ?? 0).toBeGreaterThan(0)
        expect(chunksOf(s.replies, 'asm')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'switches from x86-64 to arm64, clearing asm result to STEPPER_ABSENT with no frames or worker-error',
    async () => {
      const s = listenAsmWorker()
      try {
        s.worker.postMessage(compileReq(FACT, X86_BUILT))
        await s.wait('x86-64 result', (rs) => ofKind(rs, 'result').some((r) => partOf(r.legs, 'asm')?.status.available))

        const before = s.replies.length
        postAll(s, asmReq(1, ARM64_BUILT, 1, X86_BUILT_KEY))
        await s.wait('arm64 listing and updated result', (rs) => {
          const slice = rs.slice(before)
          const l = slice.findIndex((r) => r.kind === 'asm-listing' && r.epoch === 1)
          return l >= 0 && slice.slice(l).some((r) => r.kind === 'result')
        })
        await s.flush()

        const after = s.replies.slice(before)
        const [listing] = ofKind(after, 'asm-listing')
        expect(listing?.executable).toBe(false)
        expect(listing?.error).toBeNull()
        expect(listing?.listing?.target).toBe('arm64')
        expect(listing?.listing?.rows.length ?? 0).toBeGreaterThan(0)
        expect(asmChunks(after, 1)).toEqual([])
        expect(partOf(ofKind(after, 'result').at(-1)?.legs, 'asm')).toEqual(STEPPER_ABSENT)
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  /** **A `result` THAT NAMES NO ASM LEG HAS CLEARED THE READOUT**, so a listing that cannot run owes no other. */
  it(
    'posts no result for an arm64 listing once one has come without the asm leg a closed view dropped',
    async () => {
      const s = listenAsmWorker()
      const available = (rs: readonly RunReply[], leg: 'clif' | 'asm'): boolean =>
        ofKind(rs, 'result').some((r) => partOf(r.legs, leg)?.status.available === true)
      try {
        s.worker.postMessage(compileReq(SUM_TO, X86_BUILT))
        await s.wait('the asm result', (rs) => available(rs, 'asm'))
        s.worker.postMessage({ kind: 'drop-leg', gen: 1, key: X86_BUILT_KEY } satisfies RunRequest)
        s.worker.postMessage({
          kind: 'ensure-leg',
          gen: 1,
          epoch: 1,
          want: { view: 'clif', flags: lineFromSettings('clif', DEFAULT_SETTINGS) },
        } satisfies RunRequest)
        await s.wait('the clif result', (rs) => available(rs, 'clif'))
        expect(partOf(ofKind(s.replies, 'result').at(-1)?.legs, 'asm'), 'precondition: no asm leg').toBeUndefined()

        const mark = s.replies.length
        postAll(s, asmReq(1, ARM64_BUILT))
        await s.wait('the arm64 listing', (rs) => ofKind(rs.slice(mark), 'asm-listing').length > 0)
        await s.flush()
        expect(ofKind(s.replies.slice(mark), 'asm-listing').map((r) => r.error)).toEqual([null])
        expect(ofKind(s.replies.slice(mark), 'result')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  /** The `result` the readout shows is still the first run's, since the second has posted none. */
  it(
    'posts a result without the asm run for an arm64 listing chosen while a second x86-64 run fills',
    async () => {
      const s = listenAsmWorker({ cues: { [X86_OPT_KEY]: asmReq(2, ARM64_BUILT, 1, X86_OPT_KEY) } })
      try {
        s.worker.postMessage(compileReq(LOOP, X86_BUILT))
        await s.wait('the asm result', (rs) =>
          ofKind(rs, 'result').some((r) => partOf(r.legs, 'asm')?.status.available),
        )
        const mark = s.replies.length
        postAll(s, asmReq(1, X86_OPT, 1, X86_BUILT_KEY))
        await s.wait('the arm64 listing', (rs) => ofKind(rs, 'asm-listing').some((r) => r.epoch === 2))
        expect(asmChunks(s.replies, 1).length, 'precondition: the second run was filling').toBeGreaterThan(0)
        // Not `flush`, which the λ leg answers: this program's is declined.
        const listed = s.replies.length
        s.worker.postMessage({ kind: 'asm-load', target: 'arm64' } satisfies RunRequest)
        await s.wait('an answer after it', (rs) => ofKind(rs.slice(listed), 'asm-load').length > 0)
        expect(asmFillEnd(s.replies, 1), 'precondition: the second run was cut off mid-fill').toBe(-1)
        expect(ofKind(s.replies.slice(mark), 'result').map((r) => partOf(r.legs, 'asm'))).toEqual([STEPPER_ABSENT])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'switches mid-recording to x86-64 optimized without Blink ownership errors (Review Focus #2)',
    async () => {
      const s = listenAsmWorker({ cues: { [X86_BUILT_KEY]: asmReq(1, X86_OPT, 1, X86_BUILT_KEY) } })
      try {
        s.worker.postMessage(compileReq(LOOP, X86_BUILT))
        await s.wait('epoch 1 fill end', (rs) => asmFillEnd(rs, 1) >= 0)
        expect(asmChunks(s.replies, 0).length, 'precondition: epoch 0 was filling').toBeGreaterThan(0)
        expect(asmFillEnd(s.replies, 0), 'epoch 0 fill was cut off mid-recording').toBe(-1)

        const listingIdx = s.replies.findIndex((r) => r.kind === 'asm-listing' && r.epoch === 1)
        expect(listingIdx).toBeGreaterThanOrEqual(0)
        const [listing1] = ofKind(s.replies.slice(listingIdx), 'asm-listing')
        expect(listing1?.executable).toBe(true)
        expect(listing1?.config).toEqual(X86_OPT)
        expect(asmChunks(s.replies.slice(listingIdx), 0)).toEqual([])
        expect(asmChunks(s.replies, 1).length).toBeGreaterThan(0)
        expect(ofKind(s.replies, 'worker-error')).toEqual([])

        // Then through arm64 and back to x86-64 as built.
        postAll(s, asmReq(2, ARM64_BUILT, 1, X86_OPT_KEY))
        await s.wait('epoch 2 arm64 listing', (rs) => rs.some((r) => r.kind === 'asm-listing' && r.epoch === 2))
        postAll(s, asmReq(3, X86_BUILT, 1, ARM64_BUILT_KEY))
        await s.wait('epoch 3 asm chunk', (rs) => asmChunks(rs, 3).length > 0)
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'rewinds the asm leg cleanly from step 0 under a new epoch',
    async () => {
      const s = listenAsmWorker()
      try {
        s.worker.postMessage(compileReq(SUM_TO, X86_BUILT))
        await s.wait('epoch 0 asm ended', (rs) => doneOf(rs, 'asm') === 'ended')
        const epoch0Steps = asmChunks(s.replies, 0).flatMap((c) => c.frames.map((f) => f.step))

        s.worker.postMessage({ kind: 'rewind', gen: 1, key: X86_BUILT_KEY, epoch: 1 } satisfies RunRequest)
        await s.wait('epoch 1 asm ended', (rs) => asmChunks(rs, 1).some((c) => c.done === 'ended'))
        await s.flush()

        const epoch1Chunks = asmChunks(s.replies, 1)
        const epoch1Steps = epoch1Chunks.flatMap((c) => c.frames.map((f) => f.step))
        expect(epoch1Steps).toEqual(epoch0Steps)
        expect(epoch1Chunks.at(-1)?.frames.at(-1)?.returned).toEqual({ Value: { text: '15' } })
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'stops at Steps cap and resumes past cap on extend to finish',
    async () => {
      const s = listenAsmWorker({ capped: true })
      try {
        s.worker.postMessage(compileReq(CAPPED_LOOP, X86_BUILT))
        await s.wait('asm capped and result', (rs) => {
          const capIdx = rs.findIndex((r) => r.kind === 'frames' && r.leg === 'asm' && r.done === 'capped')
          return capIdx >= 0 && rs.slice(capIdx).some((r) => r.kind === 'result')
        })
        const cappedSteps = asmChunks(s.replies, 0).flatMap((c) => c.frames.map((f) => f.step))
        expect(cappedSteps).toEqual(Array.from({ length: cappedSteps.length }, (_, i) => i))
        const cappedResult = ofKind(s.replies, 'result').at(-1)
        expect(partOf(cappedResult?.legs, 'asm')?.status).toMatchObject({
          available: true,
          run: 'Capped',
          cap: 'Steps',
          total_steps: cappedSteps.at(-1),
        })
        expect(partOf(cappedResult?.legs, 'asm')?.value).toBe('Unfinished')

        const newestStep = cappedSteps.at(-1) ?? 0
        const beforeExtend = s.replies.length
        s.worker.postMessage({
          kind: 'head',
          gen: 1,
          key: X86_BUILT_KEY,
          epoch: 0,
          step: newestStep,
          playing: false,
          shown: true,
          oldest: 0,
        } satisfies RunRequest)
        s.worker.postMessage({ kind: 'extend', gen: 1, key: X86_BUILT_KEY, epoch: 0 } satisfies RunRequest)
        await s.wait('asm extended to ended', (rs) => {
          const slice = rs.slice(beforeExtend)
          const endIdx = slice.findIndex((r) => r.kind === 'frames' && r.leg === 'asm' && r.done === 'ended')
          return endIdx >= 0 && slice.slice(endIdx).some((r) => r.kind === 'result')
        })
        await s.flush()

        const after = s.replies.slice(beforeExtend)
        const allSteps = asmChunks(s.replies, 0).flatMap((c) => c.frames.map((f) => f.step))
        expect(allSteps).toEqual(Array.from({ length: allSteps.length }, (_, i) => i))
        expect(asmChunks(after, 0).at(-1)?.done).toBe('ended')
        expect(partOf(ofKind(after, 'result').at(-1)?.legs, 'asm')).toMatchObject({
          status: { available: true, run: 'Ended', cap: null, total_steps: allSteps.at(-1) },
          value: { Value: { text: '0' } },
        })
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'isolates Blink load failures and declined/trapping executables without worker-error (Review Focus #4)',
    async () => {
      await commands.failRequests(BLINK_JS_WATCH, 1)
      const s = listenAsmWorker()
      try {
        s.worker.postMessage(compileReq(SUM_TO, X86_BUILT))
        await s.wait('failed blink asm-load', (rs) => rs.some((r) => r.kind === 'asm-load' && r.state === 'failed'))
        await s.wait('build result despite blink failure', (rs) => settled(rs))

        expect(ofKind(s.replies, 'asm-load')).toEqual([
          { kind: 'asm-load', target: 'x86-64', state: 'loading' },
          expect.objectContaining({ kind: 'asm-load', target: 'x86-64', state: 'failed' }),
        ])
        expect(ofKind(s.replies, 'worker-error')).toEqual([])

        // Retry after clearing failure.
        const beforeRetry = s.replies.length
        s.worker.postMessage({ kind: 'asm-load', target: 'x86-64' } satisfies RunRequest)
        await s.wait('retried asm-load ready', (rs) =>
          rs.slice(beforeRetry).some((r) => r.kind === 'asm-load' && r.state === 'ready'),
        )
        expect(ofKind(s.replies.slice(beforeRetry), 'asm-load')).toEqual([
          { kind: 'asm-load', target: 'x86-64', state: 'loading' },
          { kind: 'asm-load', target: 'x86-64', state: 'ready' },
        ])

        // Declined program (clifInput() === null) posts asm-listing with error and no worker-error.
        s.worker.postMessage(compileReq(LIST_DECLINED, X86_BUILT, 2))
        await s.wait('declined asm-listing', (rs) => rs.some((r) => r.kind === 'asm-listing' && r.gen === 2))
        const declinedListing = ofKind(s.replies, 'asm-listing').find((r) => r.gen === 2) as Extract<
          RunReply,
          { kind: 'asm-listing' }
        >
        expect(declinedListing.listing).toBeNull()
        expect(declinedListing.rxmOwner, 'the declined run owns nothing, which is known').toEqual(new Int32Array(0))
        expect(declinedListing.executable).toBe(false)
        expect(declinedListing.error).toBe("the program nests deeper than the rxm lowering's 580 levels")
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'surfaces frame.error while keeping legs.asm as STEPPER_ABSENT on emulator stop error (Review Focus #4)',
    async () => {
      const stub = `
const real = await import(new URL('?real', import.meta.url).href)
export default real.default
export const machineCode = real.machineCode
export const machineCodeExecutable = real.machineCodeExecutable
export class NativeRuntime extends real.NativeRuntime {
  call() {
    throw new Error('synthetic guest trap')
  }
}
`
      await commands.stubRequest(MC_X86_WATCH, stub)
      const s = listenAsmWorker()
      try {
        s.worker.postMessage(compileReq(SUM_TO, X86_BUILT))
        await s.wait('asm error end and result', (rs) => {
          const endIdx = rs.findIndex((r) => r.kind === 'frames' && r.leg === 'asm' && r.done === 'ended')
          return endIdx >= 0 && rs.slice(endIdx).some((r) => r.kind === 'result')
        })
        await s.flush()

        const frames = asmChunks(s.replies, 0).flatMap((c) => c.frames)
        expect(frames.map((f) => f.step)).toEqual(Array.from({ length: frames.length }, (_, i) => i))
        const lastFrame = frames.at(-1)
        expect(lastFrame?.next).toBeNull()
        expect(lastFrame?.error?.message).toContain('synthetic guest trap')
        expect(partOf(ofKind(s.replies, 'result').at(-1)?.legs, 'asm')).toEqual(STEPPER_ABSENT)
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'records head([]) fault with strictly sequential step numbers and matching total_steps',
    async () => {
      const s = listenAsmWorker()
      try {
        s.worker.postMessage(compileReq('head([])', X86_BUILT))
        await s.wait('asm fault end and result', (rs) => {
          const endIdx = rs.findIndex((r) => r.kind === 'frames' && r.leg === 'asm' && r.done === 'ended')
          return endIdx >= 0 && rs.slice(endIdx).some((r) => r.kind === 'result')
        })
        await s.flush()

        const frames = asmChunks(s.replies, 0).flatMap((c) => c.frames)
        expect(frames.map((f) => f.step)).toEqual(Array.from({ length: frames.length }, (_, i) => i))
        const lastFrame = frames.at(-1)
        expect(lastFrame?.next).toBeNull()
        expect(lastFrame?.fault).toContain('head of empty list')
        expect(partOf(ofKind(s.replies, 'result').at(-1)?.legs, 'asm')).toEqual({
          status: { available: true, reason: '', run: 'Ended', cap: null, total_steps: lastFrame?.step ?? -1 },
          value: { Fault: { message: lastFrame?.fault ?? '' } },
        })
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'isolates a stepper throw mid-recording via stepperThrew without emitting worker-error',
    async () => {
      const stub = `
const real = await import(new URL('?real', import.meta.url).href)
export default real.default
export const machineCode = real.machineCode
export const machineCodeExecutable = real.machineCodeExecutable
export class NativeRuntime extends real.NativeRuntime {
  #calls = 0
  heapWindow(maxCells, maxBoxes) {
    if (this.#calls++ >= 3) throw new Error('synthetic heapWindow failure')
    return super.heapWindow(maxCells, maxBoxes)
  }
}
`
      await commands.stubRequest(MC_X86_WATCH, stub)
      const s = listenAsmWorker()
      try {
        s.worker.postMessage(compileReq(SUM_TO, X86_BUILT))
        await s.wait('asm-listing error from stepperThrew', (rs) =>
          rs.some((r) => r.kind === 'asm-listing' && r.error !== null),
        )
        await s.flush()

        const listings = ofKind(s.replies, 'asm-listing')
        expect(listings.at(-1)).toMatchObject({
          kind: 'asm-listing',
          gen: 1,
          epoch: 0,
          listing: null,
          executable: false,
        })
        expect(listings.at(-1)?.error).toContain('synthetic heapWindow failure')
        expect(ofKind(s.replies, 'worker-error')).toEqual([])

        // Stepper was dropped by stepperThrew; rewind finds nothing to step.
        const beforeRewind = s.replies.length
        s.worker.postMessage({ kind: 'rewind', gen: 1, key: X86_BUILT_KEY, epoch: 1 } satisfies RunRequest)
        await s.flush()
        expect(asmChunks(s.replies.slice(beforeRewind), 1)).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )
})
