import { beforeAll, describe, expect, it } from 'vitest'
import init, { encodings } from '../../../pkg/redextape_wasm.js'
import { DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import { EXAMPLE_ENCODINGS, EXAMPLE_GROUPS, type Example, type ExampleEncoding, type Outcome } from '../../src/examples'
import {
  DEFAULT_LLVM_KEY,
  DEFAULT_RXM_KEY,
  defaultAsmKey,
  defaultClifKey,
  defaultTmKey,
  flagsLineForTm,
  LAMBDA_KEY,
  legOfKey,
} from '../../src/flag-keys'
import { EAGER_LEGS, LEGS } from '../../src/legs'
import { DEFAULT_SETTINGS } from '../../src/program-store'
import type { FramesReply, Leg, RecordEnd, RunReply } from '../../src/protocol'
import { lineFromSettings } from '../../src/view-flags'
import { filled, paceRuns } from './harness'

/**
 * **EVERY LEG OF EVERY EXAMPLE COMES OUT WHERE THE MANIFEST DECLARES** — Plan 7 part 6a spec §4.6, which amends
 * umbrella §5's "λ and TM agree on its value within budget", which `fact(12)`'s λ leg, reducing on and on, cannot.
 *
 * **WHAT IS HELD IS EACH LEG'S OUTCOME AND THE VALUE, NOT THE DESCRIPTION'S WORDS**, which nothing here reads: one
 * that no longer said what its outcomes are would pass. It is kept in step with them by hand.
 *
 * **THE REAL WORKER, ONE `compile` PER EXAMPLE AND ENCODING**, as `worker.test.ts` asks it: a new `session-worker.ts`,
 * the example's text and language under each encoding, a CLIF view shown, every reply until the CLIF pass's own
 * `result`, then each leg not ended taken on by a `run`, as `⏭` takes it, λ's no further than `LAMBDA_STEPS`. A leg
 * `compiled` calls unavailable is declined; another's outcome is its last `done`, or a λ run at that step with none.
 *
 * **A FAILURE HERE CAN BE A TRUE ONE**: a change in how many steps a leg takes can carry it past a step cap, or a λ leg
 * past `LAMBDA_STEPS`. A leg that flips has its outcome in the manifest changed, and the example's description with
 * it, by hand.
 */

type Compiled = Extract<RunReply, { kind: 'compiled' }>
type Result = Extract<RunReply, { kind: 'result' }>

/**
 * What one run said: whether each leg was built, how each leg's run stopped and its newest step, and the values of the
 * last `result`, which the worker posts at each leg's end.
 */
type Heard = {
  readonly compiled: Compiled
  readonly done: Record<Leg, RecordEnd | null>
  readonly newest: Record<Leg, number>
  readonly result: Result
}

/**
 * How long an example's run may take before it is named as never answering. Each run's `beforeAll` is given the bound
 * and 10 s more, so the run is named here rather than by vitest's hook timeout. A curried rxML example's binary run
 * needs this much on a slow runner.
 */
const RUN_MS = 40_000

/**
 * The same bound for an example with a leg the manifest calls `capped`, whose hook is given longer too: the run records
 * every step up to the cap, far past where the others end.
 */
const CAPPED_RUN_MS = 150_000

/**
 * The bound for an example's run under unary, which takes far more TM steps than under binary: on a slow runner the
 * longest of them pass `RUN_MS`.
 */
const UNARY_RUN_MS = 60_000

/**
 * How far a λ run is taken: a λ leg the manifest calls `ended` must reach its normal form by this step, and one it
 * calls `unfinished` must not, so the bound holds the manifest both ways rather than waiting on a run that may not end.
 */
const LAMBDA_STEPS = 10_000

function compileAndRun(example: Example, encoding: ExampleEncoding, ms: number): Promise<Heard> {
  const worker = new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' })
  paceRuns(worker)
  const done: Record<Leg, RecordEnd | null> = { lambda: null, rxm: null, tm: null, clif: null, asm: null, llvm: null }
  const newest: Record<Leg, number> = { lambda: -1, rxm: -1, tm: -1, clif: -1, asm: -1, llvm: -1 }
  /** The CLIF, asm and llvm legs' chunks up to the run's post, all `filled` reads. */
  const clif: FramesReply[] = []
  const asm: FramesReply[] = []
  const llvm: FramesReply[] = []
  let compiled: Compiled | null = null
  let ran = false
  let result: Result | null = null
  let endsSinceResult = 0
  const keyOf = (leg: Leg): string =>
    leg === 'lambda'
      ? LAMBDA_KEY
      : leg === 'rxm'
        ? DEFAULT_RXM_KEY
        : leg === 'tm'
          ? defaultTmKey(encoding, null)
          : leg === 'clif'
            ? defaultClifKey('as-built')
            : leg === 'llvm'
              ? DEFAULT_LLVM_KEY
              : defaultAsmKey(DEFAULT_ASM_CONFIG)
  /** Each leg not declined has ended, or is λ at `LAMBDA_STEPS`, and the `result` on hand came after the last end. */
  const settled = (c: Compiled): boolean =>
    endsSinceResult === 0 &&
    LEGS.every(
      (leg) =>
        !c.statuses[keyOf(leg)]?.available || done[leg] !== null || (leg === 'lambda' && newest.lambda >= LAMBDA_STEPS),
    )
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      worker.terminate()
      reject(new Error(`${example.id}: no result after ${ms} ms`))
    }, ms)
    const end = (settle: () => void): void => {
      clearTimeout(timer)
      worker.terminate()
      settle()
    }
    worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
      const r = e.data
      if (r.kind === 'compiled') {
        compiled = r
        for (const leg of EAGER_LEGS) {
          if (r.first[keyOf(leg)] !== null && r.first[keyOf(leg)] !== undefined) newest[leg] = 0
        }
        return
      }
      if (r.kind === 'frames') {
        if (done[r.leg] === null && r.done !== null) endsSinceResult += 1
        done[r.leg] = r.done
        newest[r.leg] = r.frames.at(-1)?.step ?? newest[r.leg]
        if (r.leg === 'clif' && !ran) clif.push(r)
        if (r.leg === 'asm' && !ran) asm.push(r)
        if (r.leg === 'llvm' && !ran) llvm.push(r)
      } else if (r.kind === 'result') {
        // The first `result` comes before CLIF, asm and llvm record; wait until every post-result fill has landed.
        if (!ran && ![clif, asm, llvm].every(filled)) return
        result = r
        endsSinceResult = 0
        const c = compiled
        if (c === null) return end(() => reject(new Error(`${example.id}: a result with no compiled`)))
        if (!ran) {
          ran = true
          for (const leg of LEGS) {
            const key = keyOf(leg)
            if (!c.statuses[key]?.available || done[leg] !== null) continue
            worker.postMessage({ kind: 'run', gen: 1, key, epoch: 0, to: leg === 'lambda' ? LAMBDA_STEPS : null })
          }
        }
      } else if (r.kind === 'no-session' || r.kind === 'worker-error') {
        end(() => reject(new Error(`${example.id}: ${r.kind}`)))
      } else if (
        (r.kind === 'clif-load' && r.state === 'failed') ||
        (r.kind === 'clif-listing' && r.error !== null) ||
        (r.kind === 'asm-load' && r.state === 'failed') ||
        (r.kind === 'asm-listing' && r.error !== null) ||
        (r.kind === 'llvm-load' && r.state === 'failed') ||
        (r.kind === 'llvm-listing' && r.error !== null)
      ) {
        // EVERY EXAMPLE HAS CLIF, ASM AND LLVM LEGS, so a pass that builds none fails here rather than timing out.
        end(() => reject(new Error(`${example.id}: no CLIF/asm/llvm stepper: ${JSON.stringify(r)}`)))
      }
      const c = compiled
      if (ran && result !== null && c !== null && settled(c)) {
        const last = result
        end(() => resolve({ compiled: c, done, newest, result: last }))
      }
    })
    // A WORKER THAT FAILS TO LOAD, OR THROWS, IS NAMED BY ITS OWN ERROR, rather than by the timeout above a bound's length
    // later. Cancelled, so the page does not report it a second time as an error nothing handled.
    worker.addEventListener('error', (e) => {
      e.preventDefault()
      const what = e instanceof ErrorEvent && e.message !== '' ? e.message : 'the worker did not load'
      end(() => reject(new Error(`${example.id}: ${what}`)))
    })
    worker.postMessage({
      kind: 'compile',
      gen: 1,
      src: example.text,
      language: example.language,
      legs: [
        { view: 'rxm', flags: '' },
        { view: 'tm', flags: flagsLineForTm(encoding, null) },
        { view: 'clif', flags: lineFromSettings('clif', DEFAULT_SETTINGS) },
        { view: 'asm', flags: lineFromSettings('asm', DEFAULT_SETTINGS) },
        { view: 'llvm', flags: lineFromSettings('llvm', DEFAULT_SETTINGS) },
      ],
    })
  })
}

/** How a leg's run came out, in the manifest's words, or what it did instead. */
function stopOf(heard: Heard, leg: Leg): Outcome | string {
  const statusKey = Object.keys(heard.compiled.statuses).find((k) => legOfKey(k) === leg)
  if (statusKey === undefined || !heard.compiled.statuses[statusKey]?.available) return 'declined'
  const done = heard.done[leg]
  if (done === 'ended' || done === 'capped') return done
  if (done === null && leg === 'lambda' && heard.newest.lambda >= LAMBDA_STEPS) return 'unfinished'
  return `stopped on ${done} at step ${heard.newest[leg]}`
}

/**
 * **THE MANIFEST DECLARES EVERY ENCODING THE BUILD HAS, IN THE BUILD'S ORDER**: one `encodings()` lists that it did not
 * would be one a pick can keep, with no outcome to hold; and the help page names them in the manifest's order, which
 * must be the order a TM view's group lists them in, `encodings()`'s.
 */
it('declares outcomes under every encoding the build offers, in its order', async () => {
  await init()
  expect(encodings()).toEqual([...EXAMPLE_ENCODINGS])
})

describe.each(
  EXAMPLE_GROUPS.flatMap(({ examples }) =>
    examples.flatMap((example) => EXAMPLE_ENCODINGS.map((encoding) => ({ ...example, encoding }))),
  ),
)('$language $title under $encoding', ({ encoding, ...example }) => {
  let heard: Heard
  const outcomes = example.outcomes[encoding]
  const ms = LEGS.some((leg) => outcomes[leg] === 'capped')
    ? CAPPED_RUN_MS
    : encoding === 'unary'
      ? UNARY_RUN_MS
      : RUN_MS

  beforeAll(async () => {
    heard = await compileAndRun(example, encoding, ms)
  }, ms + 10_000)

  it('ends each leg as the manifest says', () => {
    expect(Object.fromEntries(LEGS.map((leg) => [leg, stopOf(heard, leg)]))).toEqual(
      Object.fromEntries(LEGS.map((leg) => [leg, outcomes[leg]])),
    )
  })

  it("carries the manifest's value on every leg with a value to carry", () => {
    for (const leg of LEGS) {
      const key = Object.keys(heard.result.legs).find((k) => legOfKey(k) === leg)
      const value = key === undefined ? undefined : heard.result.legs[key]?.value
      if (outcomes[leg] === 'declined') expect(value, leg).toBeNull()
      // A λ LEG STILL GOING AND A LEG STOPPED AT A CAP HAVE NOTHING TO HOLD: neither has reached its end.
      else if (outcomes[leg] === 'unfinished' || outcomes[leg] === 'capped') expect(value, leg).toBe('Unfinished')
      // THE LEGS THAT END AGREE ON THE RUN'S VALUE.
      else expect(value, leg).toEqual({ Value: { text: example.value } })
    }
  })
})
