import { describe, expect, it } from 'vitest'
import init, { compile } from '../../../pkg/redextape_wasm.js'
import mapFoldMl from '../../src/examples/map-fold.rxml?raw'
import { defaultTmKey, flagsLineForTm, LAMBDA_KEY, SYMBOLIC } from '../../src/flag-keys'
import { History } from '../../src/history'
import type { LanguageId } from '../../src/lsp-protocol'
import type { RunReply } from '../../src/protocol'
import { FRAME_BYTES, HISTORY_BYTES, lambdaFrameBytes, TM_RADIUS, tmFrameBytes } from '../../src/protocol'
import { SessionClient } from '../../src/session-client'
import type { LambdaState, TmState } from '../../src/types'
import { noRepaint } from '../node/session-fixtures'
import { chromiumOnly } from './engine'
import { heapNow, mean, requireHeapHarness } from './probe-fixture'

/**
 * THE MEMORY PROBE: what the session's history costs on each side of its worker. Design §4.4.
 *
 * **A MEASUREMENT, NOT A GATE.** Every assertion below is a loose sanity bound chosen to catch a BROKEN
 * measurement (a zero delta, a run that recorded nothing, a reading in the wrong units). None of them pins a
 * measured figure: a probe that failed the build the first time a browser update moved a heap reading two percent
 * would be retired within a week. The console output IS the deliverable, and `HISTORY_BYTES`'s doc in
 * `protocol.ts` records the first case's λ and unary figures.
 *
 * THE HARNESS IS `frame-cost.test.ts`'s, SHARED THROUGH `probe-fixture.ts`, AND WHAT IT NEEDS IS NOT
 * RE-DERIVED HERE: `frame-cost.test.ts` has why a heap reading is taken after a forced collection, and
 * `vite.config.ts`'s browser `launchOptions` has the two flags it launches Chromium with. Three
 * adaptations were forced by the size of what this file retains, each documented at its site: the
 * rounds RELEASE rather than accumulate, the release needs a task boundary before a collection can see
 * it, and the warm-up rounds are discarded rather than kept.
 *
 * Section and decision citations here are the 5d-i design's unless they name another.
 */

const HEAP = 'its figures are V8 heap bytes, read through performance.memory and gc, which only Chromium gives a page'

/**
 * THE PROGRAM EVERY ROUND RUNS BUT THE SYMBOLIC MACHINE'S.
 *
 * IT IS THIS ONE BECAUSE ITS TM LEG ACTUALLY FILLS THE RING. The measurement is about what
 * `HISTORY_BYTES` costs when it is spent, and almost no program spends it. This one fills the
 * ring on its TM leg's first fill, while its λ leg ends naturally, well under the budget, and that
 * asymmetry is itself reported by the first case below.
 */
const MAP =
  'fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } fn add1(x) { x + 1 } [3, 1, 2, 4].map(add1)'

/** What a round runs: a program, and the machine its TM leg is. */
type Program = { src: string; language: LanguageId; encoding: string }

const UNARY_MAP: Program = { src: MAP, language: 'redextape', encoding: 'unary' }

/**
 * An example whose symbolic machine has `MAX_TAPES` tapes, the most one is built with, so the most strings a frame. Its
 * whole run fits in the ring, and what a frame costs does not depend on a full one. **ITS RATIO IS NOT THE HIGHEST A
 * SYMBOLIC RUN HAS**: a frame has a fixed cost past what it is charged, which this many tapes hide.
 */
const SYMBOLIC_MAP_FOLD: Program = { src: mapFoldMl, language: 'redextape_ml', encoding: SYMBOLIC }

/** One session's retained history, and what the ring was told each frame cost. */
type Rings = {
  lambda: History<LambdaState> | null
  tm: History<TmState> | null
  /** Bytes the sizers charged, summed over every frame PUSHED — the units `HISTORY_BYTES` is spent in. */
  accounted: { lambda: number; tm: number }
  frames: { lambda: number; tm: number }
  /** The tapes of a TM frame, which say which machine was recorded. */
  tapes: number
}

/** A round's loaded session, and the one way to give its memory back. */
type Loaded = {
  rings: Rings
  release(): void
}

/** What a round's session runs, and which legs of it are retained. */
type Slot = { program: Program; legs: { lambda: boolean; tm: boolean } }

/**
 * Give the slot a worker of its own, which a round ends, run its program on it, and retain the frames for the legs
 * `legs` names — through a REAL `SessionClient`, the REAL `session-worker.ts`, and the REAL `History`, sized and pushed
 * exactly as `replies.ts`'s `onReply` does it.
 *
 * A LEG THE SLOT DOES NOT NAME IS RECEIVED AND DROPPED, so a slot naming one leg retains one ring of that frame
 * type, filled from the same program, because the quantity this harness measures lives entirely on THIS side of the
 * boundary. The far side holds a whole `Session` whatever the slot keeps; the last case measures what that costs.
 */
function record(slot: Slot): { rings: Rings; done: Promise<void>; worker: Worker } {
  const rings: Rings = {
    lambda: slot.legs.lambda ? new History<LambdaState>(HISTORY_BYTES) : null,
    tm: slot.legs.tm ? new History<TmState>(HISTORY_BYTES) : null,
    accounted: { lambda: 0, tm: 0 },
    frames: { lambda: 0, tm: 0 },
    tapes: 0,
  }
  let settle: (() => void) | null = null
  const done = new Promise<void>((resolve) => {
    settle = resolve
  })
  const keepLambda = (f: LambdaState): void => {
    const bytes = lambdaFrameBytes(f)
    rings.frames.lambda += 1
    rings.accounted.lambda += bytes
    rings.lambda?.push(f, bytes)
  }
  const keepTm = (f: TmState): void => {
    const bytes = tmFrameBytes(f)
    rings.frames.tm += 1
    rings.accounted.tm += bytes
    rings.tapes = f.window.length
    rings.tm?.push(f, bytes)
  }
  const { src, language, encoding } = slot.program
  const worker = new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' })
  const client = new SessionClient(
    worker,
    (r: RunReply) => {
      // STEP 0 COMES ON `compiled`, the chunks record on from step 1, and `onReply` keeps both.
      if (r.kind === 'compiled') {
        const lambdaFirst = r.first[LAMBDA_KEY] as LambdaState | null | undefined
        const tmFirst = r.first[defaultTmKey(encoding, null)] as TmState | null | undefined
        if (lambdaFirst !== null && lambdaFirst !== undefined) keepLambda(lambdaFirst)
        if (tmFirst !== null && tmFirst !== undefined) keepTm(tmFirst)
      } else if (r.kind === 'frames' && r.leg === 'lambda') {
        for (const f of r.frames) keepLambda(f)
      } else if (r.kind === 'frames' && r.leg === 'tm') {
        for (const f of r.frames) keepTm(f)
      } else if (r.kind === 'result' || r.kind === 'no-session' || r.kind === 'worker-error') {
        // TERMINAL IS `result`/`no-session`/`worker-error`: one generation produces `compiled`, then frame
        // batches, then `result`, so settling on the first reply would measure an empty ring.
        settle?.()
      }
    },
    noRepaint,
  )
  const wants = [
    { view: 'rxm', flags: '' },
    { view: 'tm', flags: flagsLineForTm(encoding, null) },
  ] as const
  client.request(client.supersede(), src, wants, language)
  return { rings, done, worker }
}

/** Run `slot`'s program in a worker of its own, retaining what `slot` names, and resolve once the run has finished. */
async function load(slot: Slot): Promise<Loaded> {
  const { rings, done, worker } = record(slot)
  await done
  return { rings, release: () => worker.terminate() }
}

describe('session memory', () => {
  /**
   * WHAT THE KNOB'S UNITS ARE ACTUALLY WORTH. `HISTORY_BYTES` is spent in `lambdaFrameBytes` and
   * `tmFrameBytes`, and neither is retained heap — they are the ring's own accounting. This measures
   * the exchange rate, one leg at a time, because the two legs do not share one, and nor do a character machine's
   * frames, of five long strings, and a symbolic machine's, of a short one a register.
   *
   * ONE LEG PER ROUND AND THE OTHER DISCARDED, so each figure is that leg's ring and nothing else.
   * Every arm still runs its whole program in the worker; only the retention differs.
   */
  it('measures what a leg of history really costs against what the ring charged it', {
    timeout: 300_000,
  }, async (ctx) => {
    chromiumOnly(ctx, HEAP)
    const collect = requireHeapHarness()
    const LAMBDA_ONLY: Slot = { program: UNARY_MAP, legs: { lambda: true, tm: false } }
    const TM_ONLY: Slot = { program: UNARY_MAP, legs: { lambda: false, tm: true } }
    const SYMBOLIC_ONLY: Slot = { program: SYMBOLIC_MAP_FOLD, legs: { lambda: false, tm: true } }

    // HELD IN THIS OUTER SCOPE, `frame-cost.test.ts`'s rule for its reason: nothing measured may be collectable
    // before the reading that depends on it being alive. BUT RELEASED BETWEEN ROUNDS RATHER THAN ACCUMULATED, so that
    // each round's `base` is a collected heap holding no earlier round's ring.
    //
    // NOTHING OUTSIDE THESE TWO CLOSURES EVER READS `held`. `release()` ends the worker and does not drop the ring,
    // so an outer reference to a round's ring would carry its frames into every later round's `base`. And since
    // `held`'s only writes are inside a closure, TS narrows it to `never` at any outer read (TS2339).
    let held: Loaded | null = null
    const releaseHeld = (): void => {
      held?.release()
      held = null
    }
    const round = async (slot: Slot): Promise<{ real: number; accounted: number; kept: number; tapes: number }> => {
      releaseHeld()
      // THE RELEASE NEEDS A TASK BOUNDARY BEFORE A COLLECTION CAN SEE IT. `release` terminates the round's worker,
      // but without this `await` the previous round's frames stay reachable across two immediate `collect()` calls,
      // and `base` would read them: a negative `real` is the signature.
      await new Promise((r) => setTimeout(r, 100))
      collect()
      collect()
      const base = heapNow()
      const loaded = await load(slot)
      held = loaded
      // TWICE, NOT ONCE, BECAUSE A λ FRAME'S SPANS ARE A `Uint8Array`. `usedJSHeapSize` still counts a typed array's
      // bytes after one forced collection once it is no longer retained.
      collect()
      collect()
      const real = heapNow() - base
      const { rings } = loaded
      const accounted = (rings.lambda ? rings.accounted.lambda : 0) + (rings.tm ? rings.accounted.tm : 0)
      const kept = (rings.lambda?.length ?? 0) + (rings.tm?.length ?? 0)
      console.log(
        `leg=${rings.lambda ? 'lambda' : `tm ${slot.program.encoding} tapes=${rings.tapes}`} real=${real} accounted=${accounted} kept=${kept} evicted=${(rings.lambda?.oldestStep ?? 0) + (rings.tm?.oldestStep ?? 0)}`,
      )
      return { real, accounted, kept, tapes: rings.tapes }
    }

    // ONE DISCARDED WARM-UP ROUND PER ARM, for `frame-cost.test.ts`'s reason: the first round pays one-time costs
    // (module fetch and compile in a fresh worker, V8's first-run tiering). Discarded rather than kept, unlike that
    // file's, because each round reads its own `base` and needs no earlier frames held. THEN ALTERNATING ROUNDS, so a
    // drift from unrelated allocation shows as noise in every arm rather than charged to whichever ran last.
    await round(LAMBDA_ONLY)
    await round(TM_ONLY)
    await round(SYMBOLIC_ONLY)
    const lam: { real: number; accounted: number }[] = []
    const tm: { real: number; accounted: number }[] = []
    const symbolic: { real: number; accounted: number; tapes: number }[] = []
    for (let r = 0; r < 3; r++) {
      lam.push(await round(LAMBDA_ONLY))
      tm.push(await round(TM_ONLY))
      symbolic.push(await round(SYMBOLIC_ONLY))
    }
    const lamReal = mean(lam.map((x) => x.real))
    const tmReal = mean(tm.map((x) => x.real))
    const symbolicReal = mean(symbolic.map((x) => x.real))
    const lamAcc = mean(lam.map((x) => x.accounted))
    const tmAcc = mean(tm.map((x) => x.accounted))
    const symbolicAcc = mean(symbolic.map((x) => x.accounted))

    // EACH FIGURE CARRIES ONE `SessionClient` AND ONE `Worker` HANDLE, the size the last case's doc gives.
    // Left in rather than subtracted: it is a small part of either figure, and a correction that small is not worth
    // the chance of subtracting it in the wrong place.
    console.log('lambda leg: real', lamReal, 'accounted', lamAcc, 'real/accounted', lamReal / lamAcc)
    console.log('tm     leg: real', tmReal, 'accounted', tmAcc, 'real/accounted', tmReal / tmAcc)
    console.log(
      'symbolic tm: real',
      symbolicReal,
      'accounted',
      symbolicAcc,
      'real/accounted',
      symbolicReal / symbolicAcc,
    )

    // Sanity only: a ratio at or near zero means nothing was retained, and one past 5 means the
    // sizers are not measuring the same objects the heap is. The figures themselves are the output,
    // and `HISTORY_BYTES`'s doc in `protocol.ts` is where the λ and unary ones are written down. **THE λ FLOOR IS 0.1
    // BECAUSE A λ FRAME'S SPANS CROSS AS BYTES**: `SPAN_BYTES` charges a span 80 and it holds 12.56
    // (`frame-cost.test.ts`), so the λ ring reads 0.1945 of its charge; a ring keeping its frames without
    // their spans read 0.048.
    expect(lamReal / lamAcc).toBeGreaterThan(0.1)
    expect(tmReal / tmAcc).toBeGreaterThan(0.5)
    expect(symbolicReal / symbolicAcc).toBeGreaterThan(0.5)
    for (const ratio of [lamReal / lamAcc, tmReal / tmAcc, symbolicReal / symbolicAcc]) expect(ratio).toBeLessThan(5)
    // THE TM RING MUST HAVE FILLED: the knob's worth is a question about a spent budget (`MAP`'s doc), and a ring
    // that never reached it answers another. The bytes pushed say so, since a ring keeps the recording that fills it.
    for (const r of tm) expect(r.accounted).toBeGreaterThanOrEqual(HISTORY_BYTES)
    // THE SYMBOLIC ARM MUST HAVE RECORDED A SYMBOLIC MACHINE OF `MAX_TAPES` TAPES: a character machine's five would
    // read a ratio inside the bounds above and answer the unary arm's question again.
    for (const r of symbolic) expect(r.tapes).toBe(64)
    releaseHeld()
  })

  /**
   * THE HALF THE HEAP HARNESS CANNOT SEE.
   *
   * `usedJSHeapSize` is a V8 isolate's figure. A worker has its own isolate and its own wasm linear
   * memory, and neither appears in the main thread's reading — measured, not assumed: an extra worker
   * driven to a result moved the main thread's heap by 11,395 bytes, which is the `Worker`
   * handle and its client and nothing else. `performance.measureUserAgentSpecificMemory` is the API
   * that would cross isolates and it is `undefined` here, because it requires cross-origin isolation
   * and `globalThis.crossOriginIsolated` is `false` under Vitest's server (both checked in the same
   * run). So the far side has to be measured in its own units, which is what this does.
   *
   * IT READS `WebAssembly.Memory.buffer.byteLength` FROM ONE MAIN-THREAD MODULE INSTANCE, not from the session's
   * worker, because a worker's memory cannot be read from outside it without a probe worker and a second protocol.
   * The number survives that simplification: the worker runs the same module and holds one whole `Session`, so its
   * baseline and its session cost what this instance's do.
   */
  it('measures the wasm linear memory a session costs, which the heap harness cannot see', async () => {
    const out = await init()
    const bytes = (): number => out.memory.buffer.byteLength

    const baseline = bytes()
    console.log('wasm module baseline after init():', baseline)

    const { session } = compile(MAP, 'unary') as {
      session: {
        stepLambda(): boolean
        stepTm(): boolean
        lambdaState(b: number): unknown
        tmState(r: number): unknown
      } | null
    }
    if (!session) throw new Error('BLOCKED: compile declined the probe program')
    const afterCompile = bytes()
    console.log('Session after compile(MAP):', afterCompile, 'growth', afterCompile - baseline)
    let sessionLambda = 0
    while (session.stepLambda() && sessionLambda < 100_000) {
      session.lambdaState(FRAME_BYTES)
      sessionLambda += 1
    }
    let sessionTm = 0
    while (session.stepTm() && sessionTm < 300_000) {
      session.tmState(TM_RADIUS)
      sessionTm += 1
    }
    const afterStepping = bytes()
    console.log(
      `Session after stepping both legs (${sessionLambda} lambda, ${sessionTm} tm):`,
      afterStepping,
      'growth',
      afterStepping - afterCompile,
    )

    const sessionCost = afterStepping - baseline
    const oneWorker = baseline + sessionCost
    console.log('one worker (baseline + Session):', oneWorker)

    // Sanity only. The module has to cost something and a session has to cost more than nothing; a reading of
    // either at 0 means it is not measuring what the names say. The figure is the output and is NOT asserted.
    expect(baseline).toBeGreaterThan(0)
    expect(sessionCost).toBeGreaterThan(0)
  })
})
