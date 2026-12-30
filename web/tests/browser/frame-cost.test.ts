import { describe, expect, it, type TestContext } from 'vitest'
import init, { compile } from '../../../pkg/redextape_wasm.js'
import initClif, { ClifSession } from '../../../pkg-clif/redextape_clif_wasm.js'
import initLlvm, { LlvmSession } from '../../../pkg-llvm/redextape_llvm_wasm.js'
import { EXAMPLES } from '../../src/examples'
import {
  CLIF_WINDOW,
  clifFrameBytes,
  FRAME_BYTES,
  HISTORY_BYTES,
  LLVM_WINDOW,
  lambdaFrameBytes,
  llvmFrameBytes,
  RXM_WINDOW,
  RXM_WORD_BYTES,
  SPAN_BYTES,
  SPAN_WIRE_BYTES,
} from '../../src/protocol'
import type { ClifState, Cut, LambdaState, LlvmState, RxmState, RxmWindow } from '../../src/types'
import { chromiumOnly } from './engine'
import { heapNow, mean } from './probe-fixture'

const HEAP = 'its figures are V8 heap bytes, read through performance.memory and gc, which only Chromium gives a page'

/**
 * What a span costs, measured in a real browser, the only place it can be measured.
 *
 * **A FRAME'S SPANS ARE ONE BYTE STRING** (`viewmodel.rs`'s `LambdaState.spans`), a `Uint8Array`, which
 * `usedJSHeapSize` counts while it is retained and for one forced collection after it is not; every λ reading here
 * is taken after two (`settle`).
 *
 * `pkg`'s generated declarations type every method's return as `any` — same reason `shapes.test.ts`
 * declares `Session` structurally rather than trusting the import.
 */
type Session = {
  stepLambda(): boolean
  lambdaState(byteBudget: number): LambdaState
  stepRxm(): boolean
  rxmState(window: RxmWindow): RxmState
  free(): void
}

/**
 * `performance.memory` is Chromium-only and non-standard, so it is not in TS's DOM lib. The cast is
 * kept local to this file rather than becoming a global declaration in `types.ts`.
 */
type MemoryPerformance = Performance & { memory?: { usedJSHeapSize: number } }

/**
 * `globalThis.gc`, put there by `--js-flags=--expose-gc` in `vite.config.ts`. Not in TS's DOM lib: it
 * does not exist in a browser nobody launched with that flag.
 */
type GlobalWithGc = typeof globalThis & { gc?: () => void }

/**
 * Picked to produce many spans over many steps, so the per-span signal is large relative to array
 * quantization: 470 β-steps at ~283 spans/frame is 132,882 spans total, which at any plausible
 * per-span cost is megabytes — comfortably above the noise floor of a single heap reading.
 */
const SRC = 'let mut n = 4; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc'

/**
 * The frames dropped from the slimmed run: same frame, `spans` removed. `step`/`text`/`cut` stay, so
 * array length, string data and object-shape overhead are present in BOTH runs and cancel out of the
 * differential.
 *
 * NOT ONLY `spans` DIFFERS. `redex_span` and `owner` are dropped here too, so the differential charges
 * them to spans as well. Dropping them is what keeps this arm a plain object literal with no
 * `LambdaState` shape behind it, and the over-attribution errs high, the safe direction for a constant
 * that is rounded up.
 */
type SlimFrame = { step: number; text: string; cut: Cut | null }

/**
 * Steps a fresh session to completion AT `FRAME_BYTES` — the budget frames actually render at, not
 * `LAMBDA_BYTE_BUDGET` — recording every frame with `pick`. Returns the recorded frames and the total
 * span count, counted from the full state regardless of what `pick` keeps, so run A and run B report
 * the identical total.
 */
function stepAll<T>(pick: (st: LambdaState) => T): { frames: T[]; totalSpans: number } {
  const { session } = compile(SRC, 'unary') as { session: Session | null }
  if (!session) throw new Error('compile declined the λ leg for the probe program')
  const frames: T[] = []
  let totalSpans = 0
  let st = session.lambdaState(FRAME_BYTES)
  for (;;) {
    totalSpans += st.spans.byteLength / SPAN_WIRE_BYTES
    frames.push(pick(st))
    if (!session.stepLambda()) break
    st = session.lambdaState(FRAME_BYTES)
  }
  session.free()
  return { frames, totalSpans }
}

describe('frame cost', () => {
  it('measures bytes per span by heap differential, not JSON size', async (ctx) => {
    chromiumOnly(ctx, HEAP)
    await init()

    const memory = (performance as MemoryPerformance).memory
    if (!memory) {
      throw new Error('BLOCKED: performance.memory is unavailable in this browser — cannot measure heap size')
    }
    if (heapNow() === 0) {
      throw new Error('BLOCKED: performance.memory.usedJSHeapSize reads 0 — cannot measure heap size')
    }

    // THE READINGS ARE TAKEN AFTER A FULL COLLECTION, AND THAT IS WHAT MAKES THEM A SIZE RATHER THAN A
    // SCHEDULE. `usedJSHeapSize` counts live objects AND garbage the collector has not got to yet, so
    // an uncollected delta across a window is "bytes allocated minus whatever the collector happened
    // to do meanwhile". Both arms allocate the same frames each round; the whole signal is that arm B's
    // spans become garbage and arm A's do not — which only shows up if the collector runs INSIDE the
    // arm-B window. It is not obliged to.
    //
    // WHEN IT DOES NOT, THE DIFFERENTIAL CAN GO EITHER WAY — this is schedule luck, not a fixed sign:
    // PARTIAL collection landing asymmetrically between the two windows carries no guaranteed sign.
    // Collecting first removes the variable: every reading below is retained heap.
    const collect = (globalThis as GlobalWithGc).gc
    if (typeof collect !== 'function') {
      throw new Error('BLOCKED: globalThis.gc is unavailable — launch Chromium with --js-flags=--expose-gc')
    }

    // Run A: full `LambdaState`, spans included. Run B: the same frames with `spans` dropped. Three of
    // each, ALTERNATING A,B,A,B,A,B — a monotonic drift from unrelated allocation would otherwise be
    // attributed to whichever run went last rather than showing up as noise in both.
    //
    // Every retained array is kept in this outer scope for the whole test, so none of them can be
    // collected before the heap readings that depend on them being alive are taken.
    const retainedFull: LambdaState[][] = []
    const retainedSlim: SlimFrame[][] = []
    const readingsA: number[] = []
    const readingsB: number[] = []
    let totalSpansA = 0
    let totalSpansB = 0

    // **TWO COLLECTIONS, NOT ONE, AROUND EVERY λ READING, SINCE A FRAME'S SPANS ARE A `Uint8Array`.** A typed array
    // that has become garbage is still counted after one forced collection and gone after a second. Arm B drops every
    // frame's spans, so with one collection its reading would keep them and the differential would read far under
    // what the spans hold.
    const settle = (): void => {
      collect()
      collect()
    }
    const roundA = (): number => {
      settle()
      const before = heapNow()
      const a = stepAll<LambdaState>((st) => st)
      settle()
      const after = heapNow()
      retainedFull.push(a.frames)
      totalSpansA = a.totalSpans
      return after - before
    }
    const roundB = (): number => {
      settle()
      const before = heapNow()
      const b = stepAll<SlimFrame>((st) => ({ step: st.step, text: st.text, cut: st.cut }))
      settle()
      const after = heapNow()
      retainedSlim.push(b.frames)
      totalSpansB = b.totalSpans
      return after - before
    }

    // ONE DISCARDED PAIR FIRST, and it is not superstition: the first pair pays one-time costs the
    // steady state does not. Its frames are RETAINED rather than dropped, because that is what puts the
    // heap in the state the measured rounds then hold constant; a warm-up whose output is collected would
    // leave the first measured round paying exactly the costs this one exists to absorb.
    roundA()
    roundB()

    for (let round = 0; round < 3; round++) {
      readingsA.push(roundA())
      readingsB.push(roundB())
    }

    // Keep every retained array alive PAST the heap readings above — asserting on `.length` here
    // forces the reference to survive to a point the optimizer cannot prove is dead before the reads.
    for (const frames of retainedFull) expect(frames.length).toBeGreaterThan(0)
    for (const frames of retainedSlim) expect(frames.length).toBeGreaterThan(0)

    expect(totalSpansA).toBe(totalSpansB)

    // The deliverable: every raw reading, visible in test output, not just the derived figure.
    console.log('run A (full LambdaState) heap deltas, bytes:', readingsA)
    console.log('run B (spans dropped) heap deltas, bytes:', readingsB)
    console.log('total spans per run:', totalSpansA)

    const meanA = mean(readingsA)
    const meanB = mean(readingsB)
    const bytesPerSpan = (meanA - meanB) / totalSpansA
    console.log('mean(A):', meanA, 'mean(B):', meanB, 'bytes/span:', bytesPerSpan)

    // A LOOSE SANITY FLOOR, NOT THE MEASURED FIGURE: it catches a broken measurement, and the console output above,
    // not this assertion, is the figure `SPAN_BYTES`' doc in `protocol.ts` quotes. **IT IS HALF OF `SPAN_WIRE_BYTES`,
    // SINCE A SPAN CROSSES AS BYTES**: arm A keeps those bytes, so a differential far under them measured something
    // other than the spans. Half, not all: the spans measure 12.56, only 0.56 a span over all of `SPAN_WIRE_BYTES`.
    expect(bytesPerSpan).toBeGreaterThanOrEqual(SPAN_WIRE_BYTES / 2)
    expect(bytesPerSpan).toBeLessThan(2000)

    // THE ONE DIRECTION WITH A CONSEQUENCE, AND IT IS GATED RATHER THAN LEFT TO THE CONSOLE. `SPAN_BYTES` is what
    // `lambdaFrameBytes` charges the ring per span, so a real cost ABOVE it means the sizer UNDER-reports and the ring
    // retains more than its budget claims. Over-reporting merely evicts early, which is why there is no matching
    // floor at `SPAN_BYTES`.
    expect(bytesPerSpan).toBeLessThanOrEqual(SPAN_BYTES)
  })
})

/**
 * An rxm frame's words, counted as `rxmFrameBytes` counts them: `rr`, the windowed locals and arguments, each shown
 * frame's saved locals, both halves of each cell, and each box's content.
 */
function rxmWords(f: RxmState): number {
  let words = 1 + f.locals.length + f.args.length + 2 * f.cells.length + f.boxes.length
  for (const frame of f.frames) words += frame.saved.length
  return words
}

/**
 * `upto(200)`: 2,813 steps, a call depth of 201 and 200 heap cells (Plan 7 part 5 spec §2.5), so its frames carry
 * every kind of word the window holds — nine locals, eight saved frames of nine locals each, and up to sixteen cells.
 */
const RXM_SRC = 'fn upto(n) { if n == 0 { nil } else { cons(n, upto(n - 1)) } } upto(200)'

/** Steps a fresh session's rxm leg to its end at `RXM_WINDOW`, recording every frame with `pick`. */
function stepRxmAll<T>(pick: (st: RxmState) => T): { frames: T[]; totalWords: number } {
  const { session } = compile(RXM_SRC, 'unary') as { session: Session | null }
  if (!session) throw new Error('compile produced no session for the rxm probe program')
  const frames: T[] = []
  let totalWords = 0
  let st = session.rxmState(RXM_WINDOW)
  for (;;) {
    totalWords += rxmWords(st)
    frames.push(pick(st))
    if (!session.stepRxm()) break
    st = session.rxmState(RXM_WINDOW)
  }
  session.free()
  return { frames, totalWords }
}

describe('rxm frame cost', () => {
  /**
   * `RXM_WORD_BYTES`, MEASURED THE WAY `SPAN_BYTES` IS: by heap differential after a full collection, full frames
   * against the same frames with every word dropped, three alternating rounds after a discarded pair. The first
   * `frame cost` case's comments carry the reasons for each of those choices and are not repeated here.
   *
   * **THE DIFFERENTIAL CHARGES THE ARRAYS TO THE WORDS**, as the λ case charges `redex_span` to spans: the slim arm
   * drops the locals, arguments, frames, cells and boxes arrays along with the words in them. The over-attribution
   * errs high, which is the safe direction for a charge the ring's budget depends on.
   */
  it('measures bytes per rxm word by heap differential, and the ring charges at least that', async (ctx) => {
    chromiumOnly(ctx, HEAP)
    await init()
    if (heapNow() === 0)
      throw new Error('BLOCKED: performance.memory.usedJSHeapSize reads 0 — cannot measure heap size')
    const collect = (globalThis as GlobalWithGc).gc
    if (typeof collect !== 'function') {
      throw new Error('BLOCKED: globalThis.gc is unavailable — launch Chromium with --js-flags=--expose-gc')
    }

    const retainedFull: RxmState[][] = []
    const retainedSlim: { step: number; pc: number }[][] = []
    const readingsA: number[] = []
    const readingsB: number[] = []
    let totalWords = 0
    const roundA = (): number => {
      collect()
      const before = heapNow()
      const a = stepRxmAll<RxmState>((st) => st)
      collect()
      const after = heapNow()
      retainedFull.push(a.frames)
      totalWords = a.totalWords
      return after - before
    }
    const roundB = (): number => {
      collect()
      const before = heapNow()
      const b = stepRxmAll((st) => ({ step: st.step, pc: st.pc }))
      collect()
      const after = heapNow()
      retainedSlim.push(b.frames)
      return after - before
    }
    roundA()
    roundB()
    for (let round = 0; round < 3; round++) {
      readingsA.push(roundA())
      readingsB.push(roundB())
    }
    for (const frames of retainedFull) expect(frames.length).toBeGreaterThan(0)
    for (const frames of retainedSlim) expect(frames.length).toBeGreaterThan(0)

    console.log('rxm run A (full RxmState) heap deltas, bytes:', readingsA)
    console.log('rxm run B (words dropped) heap deltas, bytes:', readingsB)
    console.log('rxm words per run:', totalWords, 'frames per run:', retainedFull[0]?.length)
    const bytesPerWord = (mean(readingsA) - mean(readingsB)) / totalWords
    console.log('rxm bytes/word:', bytesPerWord)

    // Sanity bounds, for the λ case's reason: they catch a broken measurement, not a machine.
    expect(bytesPerWord).toBeGreaterThan(8)
    expect(bytesPerWord).toBeLessThan(2000)
    // THE ONE DIRECTION WITH A CONSEQUENCE: a word costing more than `rxmFrameBytes` charges it means the ring keeps
    // more than its budget says, `SPAN_BYTES`' failure one leg over.
    expect(bytesPerWord).toBeLessThanOrEqual(RXM_WORD_BYTES)
  })
})

/**
 * `measure::CORPUS`'s `map30000`: a call depth of 30,000 and a heap of cons cells, so its frames fill the whole window.
 */
const CLIF_SRC =
  'fn build(n){ if n==0 {nil} else { cons(n, build(n-1)) } } ' +
  'fn map(xs,f){ if is_empty(xs){nil}else{cons(f(head(xs)),map(tail(xs),f))} } fn add1(x){x+1} map(build(30000),add1)'

/**
 * The `arithmetic` example, the one whose CLIF frames hold the fewest words, so that the part of a frame that does not
 * grow with its words weighs most against its charge.
 */
const CLIF_SMALL_SRC = EXAMPLES.find((e) => e.id === 'arithmetic')?.text ?? ''

/**
 * The fewest frames a reading holds: a run that ends sooner is filled again, so its differential stands above noise.
 */
const MIN_FRAMES = 20_000

/** One leg's stepper as a fill reads it, for `Session`'s reason above, and what the ring is charged for its frame. */
type StepperLeg<F> = {
  readonly load: () => Promise<unknown>
  readonly build: (input: unknown) => { step(): boolean; read(): F; free(): void }
  readonly charge: (frame: F) => number
}

const CLIF_LEG: StepperLeg<ClifState> = {
  load: initClif,
  build: (input) => {
    const stepper = new ClifSession(input, 'as-built')
    return {
      step: () => stepper.step(),
      read: () => stepper.state(CLIF_WINDOW) as ClifState,
      free: () => stepper.free(),
    }
  },
  charge: clifFrameBytes,
}

const LLVM_LEG: StepperLeg<LlvmState> = {
  load: initLlvm,
  build: (input) => {
    const stepper = new LlvmSession(input)
    return {
      step: () => stepper.step(),
      read: () => stepper.state(LLVM_WINDOW) as LlvmState,
      free: () => stepper.free(),
    }
  },
  charge: llvmFrameBytes,
}

type Fill<T> = { readonly frames: T[]; readonly charge: number }

/**
 * `leg`'s first fill of `src`, each frame kept with `pick`: from step 0 until the frames' charges reach
 * `HISTORY_BYTES`, where a first fill stops (`streams.ts`), or the run ends.
 */
function firstFill<F, T>(leg: StepperLeg<F>, src: string, pick: (st: F) => T): Fill<T> {
  const { session } = compile(src, 'binary') as { session: { clifInput(): unknown; free(): void } | null }
  if (!session) throw new Error('compile produced no session for the probe program')
  const stepper = leg.build(session.clifInput())
  session.free()
  const frames: T[] = []
  let charge = 0
  let st = stepper.read()
  for (;;) {
    frames.push(pick(st))
    charge += leg.charge(st)
    if (charge >= HISTORY_BYTES || !stepper.step()) break
    st = stepper.read()
  }
  stepper.free()
  return { frames, charge }
}

/** `firstFill` of `src`, again while the frames are fewer than `MIN_FRAMES` and their charges short of a fill's. */
function fills<F, T>(leg: StepperLeg<F>, src: string, pick: (st: F) => T): Fill<T> {
  const frames: T[] = []
  let charge = 0
  do {
    const fill = firstFill(leg, src, pick)
    frames.push(...fill.frames)
    charge += fill.charge
  } while (frames.length < MIN_FRAMES && charge < HISTORY_BYTES)
  return { frames, charge }
}

/**
 * **WHAT THE RING KEEPS OF A STEPPER'S FRAME, AGAINST WHAT IT IS CHARGED**, measured as the rxm case measures a word: by
 * heap differential after a full collection, full frames against the same frames emptied to their step and pc, three
 * alternating rounds after a discarded pair.
 */
async function keepsNoMoreThanCharged<F extends { readonly step: number; readonly pc: number | null }>(
  ctx: TestContext,
  leg: StepperLeg<F>,
  name: string,
  src: string,
): Promise<void> {
  chromiumOnly(ctx, HEAP)
  await init()
  await leg.load()
  if (heapNow() === 0) throw new Error('BLOCKED: performance.memory.usedJSHeapSize reads 0 — cannot measure heap size')
  const collect = (globalThis as GlobalWithGc).gc
  if (typeof collect !== 'function') {
    throw new Error('BLOCKED: globalThis.gc is unavailable — launch Chromium with --js-flags=--expose-gc')
  }

  const retainedFull: F[][] = []
  const retainedSlim: { step: number; pc: number | null }[][] = []
  const readingsA: number[] = []
  const readingsB: number[] = []
  let charge = 0
  const roundA = (): number => {
    collect()
    const before = heapNow()
    const a = fills(leg, src, (st) => st)
    collect()
    const after = heapNow()
    retainedFull.push(a.frames)
    charge = a.charge
    return after - before
  }
  const roundB = (): number => {
    collect()
    const before = heapNow()
    const b = fills(leg, src, (st) => ({ step: st.step, pc: st.pc }))
    collect()
    const after = heapNow()
    retainedSlim.push(b.frames)
    return after - before
  }
  roundA()
  roundB()
  for (let round = 0; round < 3; round++) {
    readingsA.push(roundA())
    readingsB.push(roundB())
  }
  for (const frames of retainedFull) expect(frames.length).toBeGreaterThan(0)
  for (const frames of retainedSlim) expect(frames.length).toBeGreaterThan(0)

  const frames = retainedFull[0]?.length ?? 0
  const meanCharge = charge / frames
  const bytesPerFrame = (mean(readingsA) - mean(readingsB)) / frames
  console.error(name, 'run A (full frames) heap deltas, bytes:', readingsA)
  console.error(name, 'run B (emptied) heap deltas, bytes:', readingsB)
  console.error(
    name,
    'frames per fill:',
    frames,
    'mean charge, bytes:',
    meanCharge,
    'retained bytes/frame:',
    bytesPerFrame,
  )

  // Sanity bounds, for the λ case's reason: they catch a broken measurement, not a machine.
  expect(bytesPerFrame).toBeGreaterThan(0)
  // THE ONE DIRECTION WITH A CONSEQUENCE: a frame keeping more than it is charged means the ring keeps more than
  // its budget says, `SPAN_BYTES`' failure on this leg.
  expect(bytesPerFrame).toBeLessThanOrEqual(meanCharge)
}

describe('clif frame cost', () => {
  /**
   * A `ClifValue` is an object holding a word object and an array of register names, which the charge's words must
   * cover. **ON A PROGRAM OF LARGE FRAMES AND ON ONE OF SMALL**, where the part of a frame that does not grow with its
   * words weighs most.
   */
  it.for<[string, string]>([
    ['map30000', CLIF_SRC],
    ['arithmetic', CLIF_SMALL_SRC],
  ])(
    'keeps no more of a %s CLIF frame than clifFrameBytes charges it, by heap differential',
    { timeout: 120_000 },
    ([name, src], ctx) => keepsNoMoreThanCharged(ctx, CLIF_LEG, `${name} clif`, src),
  )
})

/** 40 variables, each set twice: frames that are nearly all slots. */
const VARS = Array.from({ length: 40 }, (_, i) => i)
const LLVM_WIDE_SRC = [
  ...VARS.map((i) => `let mut v${i}: Nat = ${i};`),
  ...VARS.map((i) => `v${i} = v${i} + 1;`),
  'v0 + v39',
].join(' ')

describe('llvm frame cost', () => {
  /**
   * A slot and a temporary are each an object holding a name and a word object. **ON THE CLIF CASES' PROGRAMS AND ON ONE
   * OF WIDE FRAMES**: a cell keeps less than the slot's word it is charged, so the first two alone would pass a word
   * charge too low for a slot.
   */
  it.for<[string, string]>([
    ['map30000', CLIF_SRC],
    ['arithmetic', CLIF_SMALL_SRC],
    ['wide', LLVM_WIDE_SRC],
  ])(
    'keeps no more of a %s llvm frame than llvmFrameBytes charges it, by heap differential',
    { timeout: 120_000 },
    ([name, src], ctx) => keepsNoMoreThanCharged(ctx, LLVM_LEG, `${name} llvm`, src),
  )
})

/**
 * THE HALF `frame_cost_probe` COULD NOT MEASURE. That probe timed the Rust; the real path adds
 * `serde_wasm_bindgen` building a JS object per frame.
 *
 * IT ASSERTS A CEILING, NOT A FIGURE. A timing assertion pinned to one machine is a flaky test; what
 * this protects is the design decision — that recording a frame per step is affordable at all.
 */
describe('frame cost at the boundary', () => {
  it('renders a λ frame in well under a millisecond', async () => {
    await init()
    const { session } = compile(
      'let mut n = 4; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc',
      'unary',
    ) as {
      session: Session | null
    }
    expect(session).not.toBeNull()
    if (!session) return

    let frames = 0
    let bytes = 0
    const t0 = performance.now()
    while (session.stepLambda() && frames < 400) {
      const f = session.lambdaState(FRAME_BYTES)
      bytes += lambdaFrameBytes(f)
      frames += 1
    }
    const perFrame = (performance.now() - t0) / Math.max(frames, 1)
    session.free()

    // The number is the point; the assertions below are only a sanity floor.
    console.log(`boundary: ${frames} frames, ${perFrame.toFixed(3)} ms/frame, ${Math.round(bytes / frames)} B/frame`)
    expect(frames).toBeGreaterThan(100)
    expect(perFrame).toBeLessThan(1)
    // If a frame's real size is wildly under `lambdaFrameBytes`' estimate the ring evicts far too early.
    expect(bytes / frames).toBeGreaterThan(SPAN_BYTES)
  })
})
