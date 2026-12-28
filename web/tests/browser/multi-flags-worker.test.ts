import { describe, expect, it } from 'vitest'
import init, { parseFlags } from '../../../pkg/redextape_wasm.js'
import { EXAMPLE_GROUPS, type Example } from '../../src/examples'
import { DEFAULT_RXM_KEY, LAMBDA_KEY, type LegKey, SYMBOLIC } from '../../src/flag-keys'
import type { FramesReply, LambdaLeg, LegWant, RunReply, RunRequest, TmCompiled } from '../../src/protocol'
import type { RxmProgram, TmProgram } from '../../src/types'
import { LOOP, LOOP_SHORT } from './clif-fixture'
import { filled, LONG_SRC, paceRuns } from './harness'
import type { BlinkTaken, Cues, WasmDrop } from './heard-drops-session-worker'

const FACT = 'fn fact(n) { if n == 0 { 1 } else { n * fact(n - 1) } } fact(5)'
// `fact(5)` = 120 overflows unary TM's 64-cell width ceiling; `fact(4)` = 24 lowers under both unary and binary.
const FACT_4 = 'fn fact(n) { if n == 0 { 1 } else { n * fact(n - 1) } } fact(4)'
const CASE_MS = 90_000
const WAIT_MS = 60_000

const ALL_EXAMPLES: Example[] = EXAMPLE_GROUPS.flatMap((g) => [...g.examples])
const LARGEST_EXAMPLE = ALL_EXAMPLES.reduce((best, ex) => (ex.text.length > best.text.length ? ex : best))

/** The orders a leg is asked for again in, each request under the next epoch. */
const ASKED_AGAIN = [
  ['ensure-leg'],
  ['ensure-leg', 'ensure-leg'],
  ['ensure-leg', 'rewind'],
  ['rewind'],
  ['rewind', 'rewind'],
  ['rewind', 'ensure-leg'],
] as const

type ParsedOk = {
  readonly ok: true
  readonly key: LegKey
  readonly rxm_key: LegKey
}

async function keyFor(view: Exclude<LegWant['view'], 'lambda'> | 'llvm', flags: string): Promise<ParsedOk> {
  await init()
  const parsed = parseFlags(view, flags) as { ok: boolean; key?: string; rxm_key?: string }
  if (!parsed.ok || typeof parsed.key !== 'string' || typeof parsed.rxm_key !== 'string') {
    throw new Error(`parseFlags(${view}, ${JSON.stringify(flags)}) failed: ${JSON.stringify(parsed)}`)
  }
  return { ok: true, key: parsed.key, rxm_key: parsed.rxm_key }
}

type Heard = {
  readonly worker: Worker
  readonly replies: RunReply[]
  /** The keys whose wasm leg the session has dropped, in order. */
  readonly dropped: LegKey[]
  /** The Blink module each take from the worker's pool was given, in order, by `BlinkTaken`'s number. */
  readonly blinks: number[]
  wait(what: string, pred: (replies: readonly RunReply[]) => boolean): Promise<void>
  flush(gen?: number): Promise<void>
}

/** A worker listened to, which takes `cues`' requests by itself. */
function listenWorker(cues: Cues = {}): Heard {
  const worker = new Worker(new URL('./heard-drops-session-worker.ts', import.meta.url), {
    type: 'module',
    name: JSON.stringify(cues),
  })
  paceRuns(worker)
  const replies: RunReply[] = []
  const dropped: LegKey[] = []
  const blinks: number[] = []
  const waiters = new Set<() => void>()
  worker.addEventListener('message', (e: MessageEvent<RunReply | WasmDrop | BlinkTaken>) => {
    if (e.data.kind === 'wasm-drop') {
      dropped.push(e.data.key)
      return
    }
    if (e.data.kind === 'blink-taken') {
      blinks.push(e.data.module)
      return
    }
    replies.push(e.data)
    for (const check of [...waiters]) check()
  })
  const wait = (what: string, pred: (rs: readonly RunReply[]) => boolean): Promise<void> =>
    new Promise((resolve, reject) => {
      const done = (err: Error | null): void => {
        waiters.delete(check)
        clearTimeout(timer)
        if (err === null) resolve()
        else reject(err)
      }
      const check = (): void => {
        const failed = replies.find((r) => r.kind === 'worker-error')
        if (failed !== undefined) done(new Error(`${what}: worker-error: ${JSON.stringify(failed)}`))
        else if (pred(replies)) done(null)
      }
      const timer = setTimeout(() => {
        const seen = replies.map((r) => (r.kind === 'frames' ? `frames:${r.key}@${r.epoch}` : r.kind)).join(', ')
        done(new Error(`${what}: timed out after ${WAIT_MS} ms; heard [${seen}]`))
      }, WAIT_MS)
      waiters.add(check)
      check()
    })
  const flush = async (gen = 1): Promise<void> => {
    const mark = replies.length
    worker.postMessage({ kind: 'lambda-tree', gen, step: 0, budget: 1 } satisfies RunRequest)
    await wait('flush', (rs) => rs.slice(mark).some((r) => r.kind === 'lambda-tree'))
  }
  return { worker, replies, dropped, blinks, wait, flush }
}

const framesFor = (replies: readonly RunReply[], key: LegKey, epoch?: number): FramesReply[] =>
  replies.filter(
    (r): r is FramesReply => r.kind === 'frames' && r.key === key && (epoch === undefined || r.epoch === epoch),
  )

const ofKind = <K extends RunReply['kind']>(replies: readonly RunReply[], kind: K): Extract<RunReply, { kind: K }>[] =>
  replies.filter((r): r is Extract<RunReply, { kind: K }> => r.kind === kind)

describe('multi-flag-set session worker', () => {
  it(
    'compile_gives_two_rxm_and_two_tm_flag_sets_their_own_programs_owners_and_values',
    async () => {
      const rxm0 = (await keyFor('rxm', '')).key
      const rxmO2 = (await keyFor('rxm', '-O2')).key
      const tmUnary = (await keyFor('tm', '--encoding unary')).key
      const tmBinaryO2 = (await keyFor('tm', '-O2 --encoding binary')).key

      const s = listenWorker()
      try {
        s.worker.postMessage({
          kind: 'compile',
          gen: 1,
          src: FACT_4,
          legs: [
            { view: 'rxm', flags: '' },
            { view: 'rxm', flags: '-O2' },
            { view: 'tm', flags: '--encoding unary' },
            { view: 'tm', flags: '-O2 --encoding binary' },
          ],
        } as RunRequest)
        await s.wait('result for all 4 legs', (rs) => ofKind(rs, 'result').length >= 1)

        const [compiled] = ofKind(s.replies, 'compiled')
        expect(compiled).toBeDefined()
        const rxmProg0 = compiled?.programs[rxm0] as { program: RxmProgram } | null
        const rxmProgO2 = compiled?.programs[rxmO2] as { program: RxmProgram } | null
        const tmProgUnary = compiled?.programs[tmUnary] as { program: TmProgram } | null
        const tmProgBinaryO2 = compiled?.programs[tmBinaryO2] as { program: TmProgram } | null
        expect(rxmProg0?.program.listing.length ?? 0).toBeGreaterThan(0)
        expect(rxmProgO2?.program.listing.length ?? 0).toBeGreaterThan(0)
        expect(rxmProgO2?.program.listing).not.toEqual(rxmProg0?.program.listing)

        const index = compiled?.linkIndex
        expect(index).not.toBeNull()
        expect(Object.keys(index?.rxmOwners ?? {})).toEqual(expect.arrayContaining([rxm0, rxmO2]))
        expect(Object.keys(index?.tmOwners ?? {})).toEqual(expect.arrayContaining([tmUnary, tmBinaryO2]))
        expect(index?.rxmOwners[rxm0]).toBeInstanceOf(Int32Array)
        expect(index?.rxmOwners[rxmO2]).toBeInstanceOf(Int32Array)
        expect(index?.rxmOwners[rxm0]?.length).toBe(rxmProg0?.program.listing.length)
        expect(index?.rxmOwners[rxmO2]?.length).toBe(rxmProgO2?.program.listing.length)
        expect(index?.tmOwners[tmUnary]?.length).toBe(tmProgUnary?.program.states.length)
        expect(index?.tmOwners[tmBinaryO2]?.length).toBe(tmProgBinaryO2?.program.states.length)
        expect(tmProgBinaryO2?.program.states).not.toEqual(tmProgUnary?.program.states)

        const spanOf = (node: number | undefined): string | null => {
          const at = node === undefined ? -1 : (index?.sourceNodeId.indexOf(node) ?? -1)
          return at < 0 ? null : FACT_4.slice(index?.sourceNodeStart[at], index?.sourceNodeEnd[at])
        }
        const timesIn = (listing: readonly string[] | undefined): number =>
          listing?.findIndex((line) => line.startsWith('imul')) ?? -1
        expect(
          timesIn(rxmProg0?.program.listing),
          'precondition: the multiplication is at another line in each listing',
        ).not.toBe(timesIn(rxmProgO2?.program.listing))
        // EACH TABLE AGAINST THE PROGRAM OF ITS OWN FLAGS: a TM state is owned by the construct whose instruction it runs.
        for (const [rxm, listing, tm, states] of [
          [rxm0, rxmProg0?.program.listing, tmUnary, tmProgUnary?.program.states],
          [rxmO2, rxmProgO2?.program.listing, tmBinaryO2, tmProgBinaryO2?.program.states],
        ] as const) {
          const owners = index?.rxmOwners[rxm]
          const times = timesIn(listing)
          expect(spanOf(owners?.[times]), `the owner of ${rxm}'s multiplication`).toBe('n * fact(n - 1)')
          expect(
            states?.some((s) => s.instr === times),
            `precondition: ${tm} multiplies`,
          ).toBe(true)
          expect(Array.from(index?.tmOwners[tm] ?? []), `the owners of ${tm}'s states`).toEqual(
            states?.map((s) => (s.instr === null ? -1 : owners?.[s.instr])),
          )
        }

        for (const key of [rxm0, rxmO2, tmUnary, tmBinaryO2]) {
          expect(framesFor(s.replies, key).length, `frames streamed for ${key}`).toBeGreaterThan(0)
        }

        const [result] = ofKind(s.replies, 'result')
        for (const key of [rxm0, rxmO2, tmUnary, tmBinaryO2]) {
          expect(result?.legs[key]?.value, `value for ${key}`).toEqual({ Value: { text: '24' } })
        }
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'ensure_leg_and_drop_leg_add_and_remove_flag_sets_without_recompiling',
    async () => {
      const rxm0 = (await keyFor('rxm', '')).key
      const rxmO2 = (await keyFor('rxm', '-O2')).key

      const s = listenWorker()
      try {
        s.worker.postMessage({
          kind: 'compile',
          gen: 1,
          src: FACT,
          legs: [{ view: 'rxm', flags: '' }],
        } as RunRequest)
        await s.wait('initial result', (rs) => ofKind(rs, 'result').length >= 1)
        const compilesBefore = ofKind(s.replies, 'compiled').length

        s.worker.postMessage({
          kind: 'ensure-leg',
          gen: 1,
          want: { view: 'rxm', flags: '-O2' },
        } as RunRequest)
        await s.wait(
          'leg-ready and frames for O2',
          (rs) =>
            ofKind(rs, 'leg-ready').some((r) => r.key === rxmO2) &&
            framesFor(rs, rxmO2).some((c) => c.done === 'ended'),
        )

        const ready = ofKind(s.replies, 'leg-ready').find((r) => r.key === rxmO2)
        expect(ready?.leg).toBe('rxm')
        expect(ready?.owner).toBeInstanceOf(Int32Array)
        const o2Listing = (ready?.program as { program: { listing: string[] } } | null)?.program.listing ?? []
        expect(o2Listing.length).toBeGreaterThan(0)
        expect(ready?.owner.length).toBe(o2Listing.length)
        expect(ready?.first?.step).toBe(0)
        expect(ofKind(s.replies, 'compiled').length).toBe(compilesBefore)

        s.worker.postMessage({ kind: 'drop-leg', gen: 1, key: rxmO2 } as RunRequest)
        const afterDrop = s.replies.length
        s.worker.postMessage({ kind: 'rewind', gen: 1, key: rxm0, epoch: 1 } as RunRequest)
        await s.wait('rxm:0 rewound fill ends after O2 dropped', (rs) =>
          framesFor(rs.slice(afterDrop), rxm0, 1).some((c) => c.done === 'ended'),
        )
        await s.flush()
        expect(s.dropped, 'the flag set the session let go').toEqual([rxmO2])
        const after = ofKind(s.replies.slice(afterDrop), 'result').at(-1)
        expect(Object.keys(after?.legs ?? {}), 'the legs the next result names').toEqual(['lambda', rxm0])
        expect(ofKind(s.replies, 'compiled').length).toBe(compilesBefore)
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'shared_rxm_lowering_is_ref_counted_across_consumers',
    async () => {
      const rxmO2 = (await keyFor('rxm', '-O2')).key
      const clifO2 = (await keyFor('clif', '-O2 --cranelift-opt speed')).key

      const s = listenWorker()
      try {
        s.worker.postMessage({
          kind: 'compile',
          gen: 1,
          src: FACT,
          legs: [
            { view: 'rxm', flags: '-O2' },
            { view: 'clif', flags: '-O2 --cranelift-opt speed' },
          ],
        } as RunRequest)
        await s.wait('rxmO2 and clifO2 ended with result', (rs) => {
          const endIdx = rs.findIndex((r) => r.kind === 'frames' && r.key === clifO2 && r.done === 'ended')
          return endIdx >= 0 && rs.slice(endIdx).some((r) => r.kind === 'result')
        })
        const [compiled] = ofKind(s.replies, 'compiled')
        const o2Listing =
          (compiled?.programs[rxmO2] as { program: { listing: string[] } } | null)?.program.listing ?? []
        expect(o2Listing.length).toBeGreaterThan(0)
        const settled = ofKind(s.replies, 'result').at(-1)
        expect(settled?.legs[rxmO2]?.value).toEqual({ Value: { text: '120' } })
        expect(settled?.legs[clifO2]?.value).toEqual({ Value: { text: '120' } })

        // Dropping rxmO2 while clifO2 still references the shared lowering must leave clifO2 usable.
        s.worker.postMessage({ kind: 'drop-leg', gen: 1, key: rxmO2 } as RunRequest)
        const afterRxmDrop = s.replies.length
        s.worker.postMessage({ kind: 'rewind', gen: 1, key: clifO2, epoch: 1 } as RunRequest)
        await s.wait('clifO2 rewound cleanly after rxmO2 dropped', (rs) =>
          framesFor(rs.slice(afterRxmDrop), clifO2, 1).some((c) => c.done === 'ended'),
        )
        expect(framesFor(s.replies.slice(afterRxmDrop), clifO2, 1)[0]?.frames[0]?.step).toBe(0)
        expect(ofKind(s.replies.slice(afterRxmDrop), 'clif-listing')).toEqual([])

        // Add llvm as a second consumer of rxmO2, drop clifO2, then release llvm:<rxmO2> (the last consumer).
        s.worker.postMessage({ kind: 'llvm', gen: 1, key: rxmO2, flags: '-O2' } as RunRequest)
        await s.wait('llvm O2 answer sharing rxmO2', (rs) => ofKind(rs, 'llvm').some((r) => r.key === rxmO2))
        const llvmReply = ofKind(s.replies, 'llvm').find((r) => r.key === rxmO2)
        expect(llvmReply?.ir).not.toBeNull()
        expect(llvmReply?.rxmOwner?.length).toBe(o2Listing.length)

        s.worker.postMessage({ kind: 'drop-leg', gen: 1, key: clifO2 } as RunRequest)
        const afterClifDrop = s.replies.length
        s.worker.postMessage({ kind: 'rewind', gen: 1, key: clifO2, epoch: 2 } as RunRequest)
        await s.flush()
        expect(framesFor(s.replies.slice(afterClifDrop), clifO2, 2)).toEqual([])

        expect(s.dropped, 'no lowering let go while a view held it').toEqual([])
        s.worker.postMessage({ kind: 'drop-leg', gen: 1, key: `llvm:${rxmO2}` } as RunRequest)
        const afterLastDrop = s.replies.length
        await s.flush()
        expect(s.dropped, 'the lowering let go with its last view').toEqual([rxmO2])
        // Re-ensuring rxmO2 after the last consumer dropped must rebuild it cleanly.
        s.worker.postMessage({ kind: 'ensure-leg', gen: 1, want: { view: 'rxm', flags: '-O2' } } as RunRequest)
        await s.wait('rxmO2 re-ensured after last drop', (rs) =>
          ofKind(rs.slice(afterLastDrop), 'leg-ready').some((r) => r.key === rxmO2),
        )
        const rebuilt = ofKind(s.replies.slice(afterLastDrop), 'leg-ready').find((r) => r.key === rxmO2)
        expect(rebuilt?.owner.length).toBe(o2Listing.length)
        expect(rebuilt?.first?.step).toBe(0)
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'an_rxm_leg_over_a_lowering_another_view_holds_is_ensured_at_step_0_and_outlives_that_view',
    async () => {
      const rxmO2 = (await keyFor('rxm', '-O2')).key
      const clifO2 = (await keyFor('clif', '-O2 --cranelift-opt speed')).key

      const s = listenWorker()
      try {
        s.worker.postMessage({
          kind: 'compile',
          gen: 1,
          src: FACT,
          legs: [
            { view: 'rxm', flags: '-O2' },
            { view: 'clif', flags: '-O2 --cranelift-opt speed' },
          ],
        } as RunRequest)
        await s.wait('rxmO2 and clifO2 ended', (rs) =>
          [rxmO2, clifO2].every((key) => framesFor(rs, key).some((c) => c.done === 'ended')),
        )

        s.worker.postMessage({ kind: 'drop-leg', gen: 1, key: rxmO2 } as RunRequest)
        const mark = s.replies.length
        s.worker.postMessage({
          kind: 'ensure-leg',
          gen: 1,
          want: { view: 'rxm', flags: '-O2' },
          epoch: 1,
        } as RunRequest)
        await s.wait('rxmO2 ensured again', (rs) => ofKind(rs.slice(mark), 'leg-ready').length > 0)
        expect(s.dropped, 'precondition: the lowering stayed').toEqual([])
        const [ready] = ofKind(s.replies.slice(mark), 'leg-ready')
        expect({ key: ready?.key, first: ready?.first?.step, run: ready?.status.run }).toEqual({
          key: rxmO2,
          first: 0,
          run: 'Running',
        })
        await s.wait('rxmO2 recorded again', (rs) => framesFor(rs, rxmO2, 1).some((c) => c.done === 'ended'))
        const again = framesFor(s.replies, rxmO2, 1).flatMap((c) => c.frames.map((f) => f.step))
        const once = framesFor(s.replies, rxmO2, 0).flatMap((c) => c.frames.map((f) => f.step))
        expect(again, 'every step after the first, as recorded before').toEqual(once)

        s.worker.postMessage({ kind: 'drop-leg', gen: 1, key: clifO2 } as RunRequest)
        s.worker.postMessage({ kind: 'rewind', gen: 1, key: rxmO2, epoch: 2 } as RunRequest)
        await s.wait('rxmO2 stepped once the clif leg had gone', (rs) =>
          framesFor(rs, rxmO2, 2).some((c) => c.done === 'ended'),
        )
        expect(s.dropped, 'the lowering the rxm leg still holds').toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'a_tm_flag_set_is_ensured_at_step_0_each_time_with_its_own_owners',
    async () => {
      const flags = '--encoding binary'
      const tm = (await keyFor('tm', flags)).key

      const s = listenWorker()
      try {
        s.worker.postMessage({ kind: 'compile', gen: 1, src: FACT_4, legs: [{ view: 'tm', flags }] } as RunRequest)
        await s.wait('the TM leg compiled', (rs) => ofKind(rs, 'result').some((r) => r.gen === 1))
        const owners = ofKind(s.replies, 'compiled')[0]?.linkIndex?.tmOwners[tm]
        expect(
          owners?.some((node) => node >= 0),
          'precondition: a state a construct owns',
        ).toBe(true)
        const steps = framesFor(s.replies, tm).flatMap((c) => c.frames.map((f) => f.step))

        s.worker.postMessage({ kind: 'compile', gen: 2, src: FACT_4, legs: [{ view: 'rxm', flags: '' }] } as RunRequest)
        await s.wait('the run with no TM leg', (rs) => ofKind(rs, 'result').some((r) => r.gen === 2))
        for (const epoch of [0, 1]) {
          const mark = s.replies.length
          s.worker.postMessage({ kind: 'ensure-leg', gen: 2, want: { view: 'tm', flags }, epoch } as RunRequest)
          await s.wait(`the TM leg's result at epoch ${epoch}`, (rs) => {
            const end = rs.findIndex((r, i) => i >= mark && r.kind === 'frames' && r.key === tm && r.done === 'ended')
            return end >= 0 && rs.slice(end).some((r) => r.kind === 'result')
          })
          const heard = s.replies.slice(mark)
          const [ready] = ofKind(heard, 'leg-ready')
          expect({ key: ready?.key, leg: ready?.leg, epoch: ready?.epoch, first: ready?.first?.step }).toEqual({
            key: tm,
            leg: 'tm',
            epoch,
            first: 0,
          })
          expect(ready?.owner, `the owners at epoch ${epoch}`).toEqual(owners)
          expect(framesFor(heard, tm, epoch).flatMap((c) => c.frames.map((f) => f.step))).toEqual(steps)
          expect(ofKind(heard, 'result').at(-1)?.legs[tm]?.value).toEqual({ Value: { text: '24' } })
        }

        s.worker.postMessage({ kind: 'drop-leg', gen: 2, key: tm } as RunRequest)
        await s.flush(2)
        expect(s.dropped, 'the TM leg the session let go').toEqual([tm])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  /** A symbolic machine has a tape a register, so its names come with its own program, on each path that posts one. */
  it(
    'names_each_tm_programs_own_tapes_from_a_compile_and_from_an_ensure',
    async () => {
      const want = (encoding: string): LegWant => ({ view: 'tm', flags: `--encoding ${encoding}` })
      const s = listenWorker()
      try {
        for (const [gen, first, then] of [
          [1, 'symbolic', 'binary'],
          [2, 'binary', 'symbolic'],
        ] as const) {
          s.worker.postMessage({ kind: 'compile', gen, src: FACT_4, legs: [want(first)] } as RunRequest)
          await s.wait(`the compile under ${first}`, (rs) => ofKind(rs, 'result').some((r) => r.gen === gen))
          s.worker.postMessage({ kind: 'ensure-leg', gen, want: want(then) } as RunRequest)
          await s.wait(`the ${then} leg ensured`, (rs) => ofKind(rs, 'leg-ready').some((r) => r.gen === gen))
          const { key } = await keyFor('tm', want(first).flags)
          const sent = {
            [first]: ofKind(s.replies, 'compiled').find((r) => r.gen === gen)?.programs[key],
            [then]: ofKind(s.replies, 'leg-ready').find((r) => r.gen === gen)?.program,
          } as Record<string, TmCompiled | undefined>
          const own = sent.symbolic?.program.symbolic?.map((tape) => tape.name)
          expect(own, 'precondition: a tape a register').toContain('rr')
          expect(sent.symbolic?.tapeNames, `symbolic, after ${first}`).toEqual(own)
          expect(sent.binary?.tapeNames, `binary, after ${first}`).toEqual(['REG', 'WORK', 'STACK', 'HEAP', 'BOX'])
        }
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  /**
   * **A DECLINED LEG RECORDS NOTHING**, so no end of a recording brings the `result` that names it, which the page's
   * results line waits for.
   */
  it.each([
    ['rxm', `[${Array.from({ length: 2048 }, (_, i) => i).join(', ')}]`, { view: 'rxm', flags: '' }],
    ['tm', 'let x = 200; x + 1', { view: 'tm', flags: '--encoding unary' }],
  ] as const)(
    'a_%s_leg_declined_when_asked_for_is_named_by_a_result_right_after',
    async (_, src, want) => {
      const { key } = await keyFor(want.view, want.flags)

      const s = listenWorker()
      try {
        s.worker.postMessage({ kind: 'compile', gen: 1, src, legs: [] } satisfies RunRequest)
        await s.wait('the build’s result', (rs) => ofKind(rs, 'result').length > 0)
        const mark = s.replies.length
        for (const epoch of [0, 1])
          s.worker.postMessage({ kind: 'ensure-leg', gen: 1, want, epoch } satisfies RunRequest)
        // Answered whatever the legs are: the λ leg declines the list, and says nothing to `flush`.
        s.worker.postMessage({ kind: 'llvm', gen: 1, key: DEFAULT_RXM_KEY, flags: '--nope' } satisfies RunRequest)
        await s.wait('the answer to the last request', (rs) => ofKind(rs, 'llvm').length > 0)
        const heard = s.replies.slice(mark)
        const ready = ofKind(heard, 'leg-ready')
        expect(
          ready.map((r) => [r.key, r.status.available]),
          'precondition: declined',
        ).toEqual([
          [key, false],
          [key, false],
        ])
        expect(heard.flatMap(({ kind }) => (kind === 'leg-ready' || kind === 'result' ? [kind] : []))).toEqual([
          'leg-ready',
          'result',
          'leg-ready',
          'result',
        ])
        expect(ofKind(heard, 'result').map((r) => r.legs[key])).toEqual(
          ready.map(({ status }) => ({ status, value: null })),
        )
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'a_tm_leg_declined_before_the_first_result_is_named_by_that_one',
    async () => {
      const filling = { view: 'tm', flags: '--encoding binary' } as const
      const declined = { view: 'tm', flags: '--encoding unary' } as const
      const [fillingKey, key] = [(await keyFor('tm', filling.flags)).key, (await keyFor('tm', declined.flags)).key]

      const s = listenWorker({ [fillingKey]: [{ kind: 'ensure-leg', gen: 1, want: declined, epoch: 0 }] })
      try {
        s.worker.postMessage({ kind: 'compile', gen: 1, src: LOOP, legs: [filling] } satisfies RunRequest)
        await s.wait('the build’s result', (rs) => ofKind(rs, 'result').length > 0)
        const [ready] = ofKind(s.replies, 'leg-ready')
        expect([ready?.key, ready?.status.available], 'precondition: declined').toEqual([key, false])
        const between = s.replies.slice(
          s.replies.indexOf(ready as RunReply),
          s.replies.findIndex((r) => r.kind === 'result'),
        )
        expect(framesFor(between, fillingKey).length, 'the build went on filling').toBeGreaterThan(0)
        expect(ofKind(s.replies, 'result')[0]?.legs[key]?.status).toEqual(ready?.status)
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'a_leg_recorded_while_the_build_fills_is_in_the_builds_result_and_brings_none_before_it',
    async () => {
      const filling = { view: 'tm', flags: '--encoding binary' } as const
      const since = { view: 'rxm', flags: '-O1' } as const
      const [fillingKey, key] = [(await keyFor('tm', filling.flags)).key, (await keyFor('rxm', since.flags)).key]

      const s = listenWorker({ [fillingKey]: [{ kind: 'ensure-leg', gen: 1, want: since, epoch: 0 }] })
      try {
        s.worker.postMessage({ kind: 'compile', gen: 1, src: LOOP, legs: [filling] } satisfies RunRequest)
        await s.wait('both first fills', (rs) => [key, fillingKey].every((k) => filled(framesFor(rs, k))))
        await s.wait('a result', (rs) => ofKind(rs, 'result').length > 0)
        const last = (k: LegKey) => s.replies.lastIndexOf(framesFor(s.replies, k).at(-1) as RunReply)
        expect(last(key), 'precondition: recorded before the build was').toBeLessThan(last(fillingKey))
        const [result] = ofKind(s.replies, 'result')
        expect(s.replies.indexOf(result as RunReply)).toBeGreaterThan(last(fillingKey))
        expect(result?.legs[key]?.status.available).toBe(true)
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'a_compiles_clif_run_with_no_chunk_yet_has_its_first_before_the_rest_of_one_asked_for_since',
    async () => {
      const lines = ['--cranelift-opt speed', '--cranelift-opt none', '-O2 --cranelift-opt none']
      const [first, second, since] = await Promise.all(lines.map(async (flags) => (await keyFor('clif', flags)).key))
      const want = { view: 'clif', flags: lines[2] ?? '' } as const
      const s = listenWorker({ [first ?? '']: [{ kind: 'ensure-leg', gen: 1, want, epoch: 0 }] })
      try {
        const legs = lines.slice(0, 2).map((flags) => ({ view: 'clif', flags }) as const)
        s.worker.postMessage({ kind: 'compile', gen: 1, src: LOOP, legs } satisfies RunRequest)
        const keys = [first, second, since].map((key) => key ?? '')
        await s.wait('the three first fills', (rs) => keys.every((key) => filled(framesFor(rs, key))))
        const recorded = ofKind(s.replies, 'frames').flatMap(({ key }) => (keys.includes(key) ? [key] : []))
        const order = recorded.filter((key, i) => key !== recorded[i - 1])
        expect(order).toEqual([first, since, second, since, first, second])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  /**
   * **A LINE THAT DOES NOT PARSE NAMES NO LEG**, so the worker says nothing of one, and every other leg goes on. An llvm
   * view asks with a request of its own, which always gets an answer, since its view holds the last module until then.
   */
  it.each(['rxm', 'tm', 'clif', 'asm', 'llvm'] as const)(
    'an ensure-leg whose flags do not parse leaves the session running: %s',
    async (view) => {
      const flags = '--nope'
      const rxmO1 = (await keyFor('rxm', '-O1')).key

      const s = listenWorker()
      try {
        s.worker.postMessage({ kind: 'compile', gen: 1, src: FACT_4, legs: [{ view: 'rxm', flags: '' }] } as RunRequest)
        await s.wait('the compile', (rs) => ofKind(rs, 'result').length > 0)
        const mark = s.replies.length
        s.worker.postMessage(
          view === 'llvm'
            ? { kind: 'llvm', gen: 1, key: DEFAULT_RXM_KEY, flags }
            : ({ kind: 'ensure-leg', gen: 1, want: { view, flags } } satisfies RunRequest),
        )
        s.worker.postMessage({ kind: 'ensure-leg', gen: 1, want: { view: 'rxm', flags: '-O1' } } satisfies RunRequest)
        await s.wait('the leg asked for next', (rs) => framesFor(rs, rxmO1).some((c) => c.done === 'ended'))
        if (view === 'llvm') await s.wait('the refusal', (rs) => ofKind(rs, 'llvm').length > 0)
        await s.flush()

        const heard = s.replies.slice(mark)
        expect(ofKind(heard, 'leg-ready').map((r) => [r.key, r.status.available])).toEqual([[rxmO1, true]])
        expect([...ofKind(heard, 'clif-listing'), ...ofKind(heard, 'asm-listing')]).toEqual([])
        expect(ofKind(heard, 'llvm').map((r) => [r.ir, r.error?.includes(flags)])).toEqual(
          view === 'llvm' ? [[null, true]] : [],
        )
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'a compile builds every leg but those whose flags do not parse',
    async () => {
      const rxm0 = (await keyFor('rxm', '')).key
      const s = listenWorker()
      try {
        const bad = (['rxm', 'tm', 'clif', 'asm'] as const).map((view) => ({ view, flags: '--nope' }))
        s.worker.postMessage({
          kind: 'compile',
          gen: 1,
          src: FACT_4,
          legs: [...bad, { view: 'rxm', flags: '' }],
        } satisfies RunRequest)
        await s.wait('the result', (rs) => ofKind(rs, 'result').length > 0)
        await s.flush()
        expect(Object.keys(ofKind(s.replies, 'compiled')[0]?.statuses ?? {})).toEqual([LAMBDA_KEY, rxm0])
        expect(ofKind(s.replies, 'result').at(-1)?.legs[rxm0]?.value).toEqual({ Value: { text: '24' } })
        expect([...ofKind(s.replies, 'clif-listing'), ...ofKind(s.replies, 'asm-listing')]).toEqual([])
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  /**
   * **AN OPTIMIZED LOWERING RUNS PASSES THE DEFAULT ONE DOES NOT**, on the same wasm stack, so a program as deep as the
   * page prints whole, `depth-cap.test.ts`'s at its limit, has to come through them too. A unary TM may decline it, so
   * the binary and symbolic ones are what run it.
   */
  it(
    'the deepest program the default flags run also answers at -O1 and -O2',
    async () => {
      const levels = ['-O1', '-O2']
      const wants = [
        ...levels.map((flags) => ({ view: 'rxm', flags }) as const),
        ...['unary', 'binary', SYMBOLIC].flatMap((encoding) =>
          levels.map((level) => ({ view: 'tm', flags: `${level} --encoding ${encoding}` }) as const),
        ),
      ]
      const keys = await Promise.all(wants.map(async ({ view, flags }) => (await keyFor(view, flags)).key))
      const runKeys = keys.slice(-2 * levels.length)
      const s = listenWorker()
      try {
        s.worker.postMessage({
          kind: 'compile',
          gen: 1,
          src: 'let x: Nat = 997; x + 1',
          legs: [
            { view: 'rxm', flags: '' },
            { view: 'tm', flags: '' },
          ],
        } satisfies RunRequest)
        await s.wait('the run at the default flags', (rs) => ofKind(rs, 'result').length > 0)
        const rxm = ofKind(s.replies, 'result').at(-1)?.legs[DEFAULT_RXM_KEY]
        expect(rxm?.value, 'precondition: the default flags run it').toEqual({ Value: { text: '998' } })

        for (const want of wants) s.worker.postMessage({ kind: 'ensure-leg', gen: 1, want } satisfies RunRequest)
        await s.wait('each optimized leg', (rs) => ofKind(rs, 'leg-ready').length >= keys.length)
        await s.wait('a result once each TM that runs it has ended', (rs) => {
          const ends = runKeys.map((key) =>
            rs.findIndex((r) => r.kind === 'frames' && r.key === key && r.done === 'ended'),
          )
          return !ends.includes(-1) && rs.slice(Math.max(...ends)).some((r) => r.kind === 'result')
        })
        await s.flush()
        const ready = ofKind(s.replies, 'leg-ready')
        expect(ready.map((r) => r.key)).toEqual(keys)
        expect(ready.filter((r) => r.leg === 'rxm').map((r) => r.status.available)).toEqual([true, true])
        const legs = ofKind(s.replies, 'result').at(-1)?.legs
        expect(runKeys.map((key) => legs?.[key]?.value)).toEqual(runKeys.map(() => ({ Value: { text: '998' } })))
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  /**
   * **THE BUILD OWES ONE `result`, POSTED WHEN ITS LAST LEG HAS FILLED OR GONE**: the TM leg is the last to fill, so
   * dropping it then is what posts that `result`.
   */
  it(
    'a_leg_dropped_as_the_last_of_the_build_to_fill_is_not_in_the_result',
    async () => {
      const flags = '--encoding binary'
      const rxm0 = (await keyFor('rxm', '')).key
      const tm = (await keyFor('tm', flags)).key

      const s = listenWorker({ [tm]: [{ kind: 'drop-leg', gen: 1, key: tm }] })
      try {
        s.worker.postMessage({
          kind: 'compile',
          gen: 1,
          src: LOOP,
          legs: [
            { view: 'rxm', flags: '' },
            { view: 'tm', flags },
          ],
        } as RunRequest)
        await s.wait('the build’s result', (rs) => ofKind(rs, 'result').length > 0)
        expect(
          framesFor(s.replies, tm).map((c) => c.done),
          'precondition: the TM leg was dropped as it filled',
        ).toEqual([null])
        expect(Object.keys(ofKind(s.replies, 'result')[0]?.legs ?? {})).toEqual(['lambda', rxm0])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  /**
   * **BEFORE THE BUILD'S `result` THERE IS NO POSTED PART TO KEEP FOR A LEG IN ITS FILL** (`keepInFlight`), so the
   * first request to take the leg back to step 0 holds the one it found, and a second, which finds the leg in the fill
   * that followed, leaves it. The leg's run has ended when it is asked for again, while the last leg of the build
   * fills; dropping that leg then posts the build's `result` with the one asked for again short of its end.
   */
  it.each(
    (
      [
        ['rxm', LOOP_SHORT, { view: 'rxm', flags: '' }, { view: 'tm', flags: '--encoding binary' }],
        [
          'tm',
          'let mut n = 3; while n > 0 { n = n - 1; } n',
          { view: 'tm', flags: '--encoding binary' },
          { view: 'tm', flags: '--encoding unary' },
        ],
      ] as const
    ).flatMap(([name, ...rest]) => ASKED_AGAIN.map((asks) => [name, asks.join('_then_'), asks, ...rest] as const)),
  )(
    '%s_leg_asked_again_by_%s_before_the_first_result_keeps_the_end_it_reached_in_it',
    async (_name, _asks, asks, src, ended, last) => {
      const key = (await keyFor(ended.view, ended.flags)).key
      const lastKey = (await keyFor(last.view, last.flags)).key
      const again = asks.map((kind, i): RunRequest => {
        const epoch = i + 1
        return kind === 'rewind' ? { kind, gen: 1, key, epoch } : { kind, gen: 1, want: ended, epoch }
      })

      const s = listenWorker({ [lastKey]: [...again, { kind: 'drop-leg', gen: 1, key: lastKey }] })
      try {
        s.worker.postMessage({ kind: 'compile', gen: 1, src, legs: [ended, last] } as RunRequest)
        const recorded = () => framesFor(s.replies, key, asks.length)
        await s.wait('the leg recorded again', () => recorded().some((c) => c.done !== null))
        expect(framesFor(s.replies, key, 0).at(-1)?.done, 'precondition: its run ended in its first fill').toBe('ended')
        expect(
          framesFor(s.replies, lastKey).map((c) => c.done),
          'precondition: the last leg was dropped as it filled',
        ).toEqual([null])
        const [result] = ofKind(s.replies, 'result')
        expect(
          s.replies.indexOf(result as RunReply),
          'precondition: the result came before the leg recorded again',
        ).toBeLessThan(s.replies.indexOf(recorded()[0] as RunReply))
        const status = result?.legs[key]?.status
        expect(status !== undefined && 'run' in status ? status.run : null).toBe('Ended')
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  /**
   * **ONCE THE FILL THAT FOLLOWED IS OVER, A REQUEST HOLDS THE PART IT FINDS.** The λ leg is rewound a chunk into the
   * build's fill, and again once it has recorded a whole window, which ends its fill with no `result`; dropping the TM
   * leg then posts the build's.
   */
  it(
    'a_leg_rewound_again_once_its_fill_is_over_keeps_the_later_part_in_the_first_result',
    async () => {
      const flags = '--encoding unary'
      const tm = (await keyFor('tm', flags)).key
      const s = listenWorker({
        [LAMBDA_KEY]: [{ kind: 'rewind', gen: 1, key: LAMBDA_KEY, epoch: 1 }],
        [tm]: [
          { kind: 'rewind', gen: 1, key: LAMBDA_KEY, epoch: 2 },
          { kind: 'drop-leg', gen: 1, key: tm },
        ],
      })
      try {
        s.worker.postMessage({
          kind: 'compile',
          gen: 1,
          src: LONG_SRC,
          legs: [{ view: 'tm', flags }],
        } as RunRequest)
        await s.wait('the build’s result', (rs) => ofKind(rs, 'result').length > 0)
        const again = framesFor(s.replies, LAMBDA_KEY, 1) as FramesReply<'lambda'>[]
        expect(filled(again), 'precondition: the λ leg recorded a whole window again').toBe(true)
        expect(again.at(-1)?.done, 'precondition: short of its end').toBeNull()
        const newest = (epoch: number) => framesFor(s.replies, LAMBDA_KEY, epoch).at(-1)?.frames.at(-1)?.step ?? -1
        expect(newest(1), 'precondition: past where the first rewind found it').toBeGreaterThan(newest(0))
        const part = ofKind(s.replies, 'result')[0]?.legs[LAMBDA_KEY] as LambdaLeg | undefined
        expect(part?.state?.step).toBe(newest(1))
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  /** The page has the run its view is to go to first, before the one that view still shows (`compileWants`). */
  it.each(['clif', 'asm'] as const)(
    'a_compile_records_its_two_%s_runs_one_whole_after_the_other_in_its_order',
    async (view) => {
      const lines = ['--cranelift-opt speed', '--cranelift-opt none']
      const keys = await Promise.all(lines.map(async (flags) => (await keyFor(view, flags)).key))
      const s = listenWorker()
      try {
        const legs = lines.map((flags) => ({ view, flags }))
        s.worker.postMessage({ kind: 'compile', gen: 1, src: LOOP, legs } satisfies RunRequest)
        await s.wait('both first fills', (rs) => keys.every((key) => filled(framesFor(rs, key))))
        const recorded = ofKind(s.replies, 'frames').flatMap(({ key }) => (keys.includes(key) ? [key] : []))
        expect(recorded.length, 'precondition: more than a chunk each').toBeGreaterThan(4)
        expect(recorded.filter((key, i) => key !== recorded[i - 1])).toEqual(keys)
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'two_concurrent_x86_asm_legs_step_independently',
    async () => {
      const asm0 = (await keyFor('asm', '')).key
      const asmO2 = (await keyFor('asm', '-O2 --cranelift-opt speed')).key
      const asmO1 = (await keyFor('asm', '-O1 --cranelift-opt speed')).key

      const s = listenWorker()
      try {
        s.worker.postMessage({
          kind: 'compile',
          gen: 1,
          src: FACT,
          legs: [
            { view: 'asm', flags: '' },
            { view: 'asm', flags: '-O2 --cranelift-opt speed' },
          ],
        } as RunRequest)
        await s.wait('both x86-64 asm legs ended with result', (rs) => {
          const end0 = framesFor(rs, asm0).some((c) => c.done === 'ended')
          const endO2 = framesFor(rs, asmO2).some((c) => c.done === 'ended')
          if (!end0 || !endO2) return false
          const lastEndIdx = Math.max(
            rs.findIndex((r) => r.kind === 'frames' && r.key === asm0 && r.done === 'ended'),
            rs.findIndex((r) => r.kind === 'frames' && r.key === asmO2 && r.done === 'ended'),
          )
          return rs.slice(lastEndIdx).some((r) => r.kind === 'result')
        })

        const listings = ofKind(s.replies, 'asm-listing')
        expect(listings.find((l) => l.key === asm0)?.executable).toBe(true)
        expect(listings.find((l) => l.key === asmO2)?.executable).toBe(true)
        expect(framesFor(s.replies, asm0).length).toBeGreaterThan(0)
        expect(framesFor(s.replies, asmO2).length).toBeGreaterThan(0)

        const finalResult = ofKind(s.replies, 'result').at(-1)
        expect(finalResult?.legs[asm0]?.value).toEqual({ Value: { text: '120' } })
        expect(finalResult?.legs[asmO2]?.value).toEqual({ Value: { text: '120' } })
        expect(ofKind(s.replies, 'worker-error')).toEqual([])

        expect(s.blinks, "the load's module, given back and reused, and one more for the second leg").toEqual([0, 0, 1])

        // Drop one leg and ensure a third x86-64 asm leg so the pooled Blink module is reused cleanly.
        s.worker.postMessage({ kind: 'drop-leg', gen: 1, key: asm0 } as RunRequest)
        const mark = s.replies.length
        s.worker.postMessage({
          kind: 'ensure-leg',
          gen: 1,
          want: { view: 'asm', flags: '-O1 --cranelift-opt speed' },
        } as RunRequest)
        await s.wait('reused Blink pool asm leg ended', (rs) => {
          const slice = rs.slice(mark)
          const endIdx = slice.findIndex((r) => r.kind === 'frames' && r.key === asmO1 && r.done === 'ended')
          return endIdx >= 0 && slice.slice(endIdx).some((r) => r.kind === 'result')
        })
        expect(ofKind(s.replies.slice(mark), 'asm-listing').find((l) => l.key === asmO1)?.executable).toBe(true)
        expect(ofKind(s.replies.slice(mark), 'result').at(-1)?.legs[asmO1]?.value).toEqual({ Value: { text: '120' } })
        expect(s.blinks.slice(3), 'the third leg on the module the dropped one gave back').toEqual([0])

        s.worker.postMessage({
          kind: 'compile',
          gen: 2,
          src: FACT,
          legs: [
            { view: 'asm', flags: '' },
            { view: 'asm', flags: '-O2 --cranelift-opt speed' },
          ],
        } as RunRequest)
        await s.wait('the next compile’s asm legs to end', (rs) =>
          [asm0, asmO2].every((key) => framesFor(rs, key).some((c) => c.gen === 2 && c.done === 'ended')),
        )
        expect(s.blinks.slice(4).sort(), "the next compile on the two the last one's legs gave back").toEqual([0, 1])
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'llvm_at_o2_builds_lowering_on_demand_without_rxm_pane',
    async () => {
      const o2RxmKey = (await keyFor('llvm', '-O2')).rxm_key
      const rxm0 = (await keyFor('rxm', '')).key

      const s = listenWorker()
      try {
        s.worker.postMessage({
          kind: 'compile',
          gen: 1,
          src: FACT,
          legs: [{ view: 'rxm', flags: '' }],
        } as RunRequest)
        await s.wait('compiled without O2', (rs) => ofKind(rs, 'compiled').length === 1)
        const [compiled] = ofKind(s.replies, 'compiled')
        expect(Object.keys(compiled?.linkIndex?.rxmOwners ?? {})).toEqual([rxm0])

        s.worker.postMessage({
          kind: 'llvm',
          gen: 1,
          key: o2RxmKey,
          flags: '-O2',
        } as RunRequest)
        await s.wait('llvm O2 answer', (rs) => ofKind(rs, 'llvm').some((r) => r.key === o2RxmKey))
        await s.flush()

        const reply = ofKind(s.replies, 'llvm').find((r) => r.key === o2RxmKey)
        expect(reply?.ir).not.toBeNull()
        expect(reply?.ir?.lines.length ?? 0).toBeGreaterThan(0)
        expect(reply?.rxmOwner).toBeInstanceOf(Int32Array)
        expect(reply?.rxmOwner?.length ?? 0).toBeGreaterThan(0)
        expect(reply?.trapped).toBe(false)
        expect(reply?.error).toBeNull()

        // Ensure the O2 rxm leg afterwards and verify `llvm`'s owner table matches O2 rather than O0.
        const mark = s.replies.length
        s.worker.postMessage({ kind: 'ensure-leg', gen: 1, want: { view: 'rxm', flags: '-O2' } } as RunRequest)
        await s.wait('leg-ready for O2 rxm', (rs) =>
          ofKind(rs.slice(mark), 'leg-ready').some((r) => r.key === o2RxmKey),
        )
        const o2Ready = ofKind(s.replies.slice(mark), 'leg-ready').find((r) => r.key === o2RxmKey)
        expect(Array.from(reply?.rxmOwner ?? [])).toEqual(Array.from(o2Ready?.owner ?? []))
        expect(Array.from(reply?.rxmOwner ?? [])).not.toEqual(Array.from(compiled?.linkIndex?.rxmOwners[rxm0] ?? []))
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )

  it(
    'four_rxm_flag_sets_answer_the_largest_example_and_name_only_nodes_with_a_source_span',
    async () => {
      const flagLines = ['', '-O1', '-O2', '-O2 --no-opt dce'] as const
      const keys = await Promise.all(flagLines.map(async (f) => (await keyFor('rxm', f)).key))

      const s = listenWorker()
      try {
        s.worker.postMessage({
          kind: 'compile',
          gen: 1,
          src: LARGEST_EXAMPLE.text,
          language: LARGEST_EXAMPLE.language,
          legs: flagLines.map((flags) => ({ view: 'rxm', flags })),
        } as RunRequest)
        await s.wait('all 4 rxm flag sets settled', (rs) => ofKind(rs, 'result').length >= 1)

        const [compiled] = ofKind(s.replies, 'compiled')
        const [result] = ofKind(s.replies, 'result')
        expect(compiled?.linkIndex).not.toBeNull()
        const sourceNodes = new Set(Array.from(compiled?.linkIndex?.sourceNodeId ?? []))
        expect(sourceNodes.size).toBeGreaterThan(0)

        const expected = { Value: { text: LARGEST_EXAMPLE.value } }
        for (const key of keys) {
          expect(result?.legs[key]?.value, `value for ${key}`).toEqual(expected)
          const owners = compiled?.linkIndex?.rxmOwners[key]
          expect(owners, `rxmOwners entry for ${key}`).toBeInstanceOf(Int32Array)
          expect(
            owners?.some((node) => node >= 0),
            `an instruction of ${key} with an owner`,
          ).toBe(true)
          for (const node of owners ?? []) {
            if (node >= 0) expect(sourceNodes.has(node), `node ${node} in ${key}`).toBe(true)
          }
        }
        expect(ofKind(s.replies, 'worker-error')).toEqual([])
      } finally {
        s.worker.terminate()
      }
    },
    CASE_MS,
  )
})
