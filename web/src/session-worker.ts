/**
 * The worker that owns the `Session`.
 *
 * THE HANDLE CANNOT LEAVE THIS THREAD. `Session` is an opaque wasm-bindgen object with no serialized
 * form, so the worker owns it and answers questions about it rather than handing it over. That is
 * also why `captureClasses`, `encodings` and `tokenClasses`, free functions that take no session, are
 * called straight through on the main thread: there is nothing for a worker to own, and a round trip
 * to reach one would be lag bought for nothing.
 *
 * THE SESSION OUTLIVES ITS MESSAGE: `[continue]` needs it alive to resume. Exactly one is live at a
 * time and it is freed BEFORE the next compile, which makes a window with two sessions alive strictly
 * zero rather than merely bounded.
 *
 * **`claimLive` (`claim.ts`) RUNS AT THE TOP OF EVERY REQUEST THAT BUILDS ANYTHING**, so this thread owns one
 * wasm handle at a time (design §4.2): the property §4.2 names as the reason decision 3 (one worker per session) is
 * safe, and the property `tests/browser/pool-isolation.test.ts` asserts a shared worker cannot have.
 *
 * **ONE SESSION, PLUS AT MOST ONE CLIF STEPPER BUILT FROM IT AND DROPPED WITH IT.** The stepper lives on `live`, is
 * freed with the session or by a `clif` request, and is built only while a CLIF view is shown, once the run's other
 * legs have posted their `result`. `pkg-clif` is loaded when the page asks, for a stepper or on intent, and never
 * before.
 *
 * **LOGIC PUT HERE IS INVISIBLE TO THE COVERAGE GATE** — `vite.config.ts` excludes this module from
 * the `include` set for a measured instrumentation reason (v8 coverage does not attach to a dedicated
 * worker's context), so a new untested branch in this file moves none of the four numbers. That is
 * why the order a build runs in is `claim.ts`'s and `streams.ts`'s, and only the wasm calls and the
 * state they touch live here.
 *
 * Section and decision citations here are the 5d-i design's unless they name another.
 */
import init, { type InitOutput, tapeNames } from '../../pkg/redextape_wasm.js'
import type { McExecutable } from '../bindings/McExecutable'
import { AsmStepper, type BlinkRawModule, type NativeRuntimeLike } from './asm-exec'
import { type AsmHandle, AsmSession } from './asm-session'
import { ASM_COPY, type AsmConfig, DEFAULT_ASM_CONFIG } from './asm-view'
import { type Claim, claimLive, liveHandle } from './claim'
import { type ClifHandle, type ClifModule, clifLoader, type McModule, type McX86Module } from './clif-loader'
import { LEGS, perLeg, unhandled } from './legs'
import type { LinkIndexWire } from './link'
import type {
  CopyLeg,
  HeldLegs,
  LambdaLeg,
  LambdaTreeWire,
  Leg,
  Listing,
  McTarget,
  ResultLegs,
  RunReply,
  RunRequest,
  RxmLeg,
  TmLeg,
} from './protocol'
import {
  ASM_ABSENT,
  asmCompileStatus,
  CLIF_ABSENT,
  CLIF_WINDOW,
  clifCompileStatus,
  clifPart,
  EXTEND_CELLS,
  EXTEND_STEPS,
  endOf,
  FRAME_BYTES,
  keepDecided,
  keepInFlight,
  LAMBDA_BYTE_BUDGET,
  LAMBDA_TREE_NODES,
  LEG_FRAME_BYTES,
  RXM_WINDOW,
  rxmRecordEnd,
  TM_RADIUS,
} from './protocol'
import { compileSession } from './session-compile'
import { type RecordLeg, Streams } from './streams'
import type {
  Decoded,
  Diagnostic,
  LambdaState,
  LambdaStatus,
  McListing,
  RxmProgram,
  RxmState,
  RxmStatus,
  RxmWindow,
  Span,
  TmProgram,
  TmState,
  TmStatus,
} from './types'

/**
 * The wasm-bindgen `Session`, described structurally — `pkg`'s generated declarations type every
 * method's return as `any`, so the shapes have to be asserted somewhere, and once is here.
 */
type Session = {
  lambdaStatus(): LambdaStatus
  lambdaState(byteBudget: number): LambdaState
  lambdaValue(): Decoded
  stepLambda(): boolean
  lambdaTree(step: number, nodeBudget: number): LambdaTreeWire
  raiseLambdaCap(extra: number): void
  rewindLambda(): void
  forgetLambdaBefore(step: number): void
  tmStatus(): TmStatus
  tmCompileCapped(): boolean
  tmProgram(): TmProgram
  tmState(radius: number): TmState
  stepTm(): boolean
  raiseTmCap(extraSteps: number, extraCells: number): void
  rewindTm(): void
  tmValue(): Decoded
  rxmStatus(): RxmStatus
  rxmCompileCapped(): boolean
  rxmProgram(): RxmProgram
  rxmState(window: RxmWindow): RxmState
  stepRxm(): boolean
  raiseRxmCap(extraSteps: number): void
  rewindRxm(): void
  rxmValue(): Decoded
  sourceSpan(node: number): Span | null
  linkIndex(byteBudget: number): LinkIndexWire
  /**
   * What a CLIF stepper is built from, the rxm program, its type and compile's rxm caps, or `null` for a program the
   * rxm leg declined. **`unknown`**: only `ClifSession`'s constructor reads it.
   */
  clifInput(): unknown
  free(): void
}

type CompileResult = { diagnostics: Diagnostic[]; session: Session | null }

/**
 * Exactly what this worker uses of its global scope.
 *
 * DECLARED RATHER THAN PULLED FROM THE `WebWorker` LIB, because that lib and `DOM` declare `self` and
 * `postMessage` incompatibly and `skipLibCheck` does not reconcile two libs.
 */
type WorkerScope = {
  addEventListener(type: 'message', handler: (e: MessageEvent<RunRequest>) => void): void
  postMessage(message: RunReply, transfer?: Transferable[]): void
}
const ctx = self as unknown as WorkerScope

/** The wasm module's exports once `init` resolves: the λ leg's memory is read off them (`StreamHost.memory`). */
let wasm: InitOutput | null = null
const ready = init().then((output) => {
  wasm = output
})

/**
 * `pkg-clif`, loaded the first time the page asks for it, for a stepper or on intent, and kept once it loads. **A
 * LITERAL SPECIFIER**, which the licence scan reads to find the package's licences.
 */
const loadClif = clifLoader<ClifModule>(async () => {
  const clif = await import('../../pkg-clif/redextape_clif_wasm.js')
  await clif.default()
  return clif
})

/**
 * Each target's machine code package, loaded the first time the page asks for that target, and kept once it loads.
 * **LITERAL SPECIFIERS**, one per package, for `loadClif`'s reason.
 */
const loadMc: { readonly [T in McTarget]: () => Promise<McModule> } = {
  'x86-64': clifLoader<McModule>(async () => {
    const mc = await import('../../pkg-mc-x86-64/redextape_mc_wasm.js')
    await mc.default()
    return mc
  }),
  arm64: clifLoader<McModule>(async () => {
    const mc = await import('../../pkg-mc-arm64/redextape_mc_wasm.js')
    await mc.default()
    return mc
  }),
}

/** The targets whose package is in, after which a load fetches nothing and says nothing of loading. */
const mcIn = new Set<McTarget>()

/** `target`'s package, loaded or already in, said to the page as an `mc-load`: `loadClifAndSay`'s twin. */
async function loadMcAndSay(target: McTarget): Promise<McModule | null> {
  if (!mcIn.has(target)) ctx.postMessage({ kind: 'mc-load', target, state: 'loading' })
  let mc: McModule
  try {
    mc = await loadMc[target]()
  } catch (e) {
    ctx.postMessage({ kind: 'mc-load', target, state: 'failed', error: String(e) })
    return null
  }
  mcIn.add(target)
  ctx.postMessage({ kind: 'mc-load', target, state: 'ready' })
  return mc
}

/**
 * Blink WASM emulator, loaded lazily only for executable `x86-64` asm sessions. Literal specifier so the licence scan
 * and bundler chunking see it statically.
 */
const loadBlink = clifLoader<BlinkRawModule>(async () => {
  const mod = await import('../vendor/blink/blinkenlib.js')
  return await mod.default({ noInitialRun: true, print: () => {}, printErr: () => {} })
})

/** Targets whose asm packages are ready (`x86-64` includes Blink). */
const asmIn = new Set<McTarget>()

type AsmLoaded = { readonly mc: McModule; readonly blink: BlinkRawModule | null }

/**
 * Load asm packages for `target` and post `asm-load`. `arm64` loads `pkg-mc-arm64` alone and never touches
 * `loadBlink()`.
 */
async function loadAsmAndSay(target: McTarget): Promise<AsmLoaded | null> {
  if (!asmIn.has(target)) ctx.postMessage({ kind: 'asm-load', target, state: 'loading' })
  let loaded: AsmLoaded
  try {
    if (target === 'x86-64') {
      const [mc, blink] = await Promise.all([loadMc['x86-64'](), loadBlink()])
      loaded = { mc, blink }
    } else {
      const mc = await loadMc.arm64()
      loaded = { mc, blink: null }
    }
  } catch (e) {
    ctx.postMessage({ kind: 'asm-load', target, state: 'failed', error: String(e) })
    return null
  }
  asmIn.add(target)
  ctx.postMessage({ kind: 'asm-load', target, state: 'ready' })
  return loaded
}

/**
 * The `mc` requests of generation `gen` taken so far whose package was in, settled once each has answered or been
 * dropped: what a `clif` request of `gen` taken after them waits on before it builds (`onClif`). **ONE GENERATION'S
 * ALONE**: a request waits on its run's `result`, which a superseded run never posts, so an older generation's would
 * hold a newer `clif` for good. **NONE WHOSE PACKAGE IS STILL TO LOAD**: the listing must never wait on a download.
 */
let mcTaken: { readonly gen: number; readonly done: Promise<void> } = { gen: 0, done: Promise.resolve() }

/**
 * Answer an `mc` request from the live session's `clifInput()`. **AFTER THE RUN'S `result`**, as a CLIF pass is, so a
 * compile never waits on it, **AND, ITS PACKAGE IN, BEFORE A `clif` REQUEST TAKEN AFTER IT BUILDS**, so that the code
 * of a listing switched to lands before the listing (machine code panel design §6, *Building*); the page asks only
 * once a package is in, and a request whose package is still to load holds no listing back. **EVERY AWAIT IS
 * FOLLOWED BY A CHECK THAT THE GENERATION IS STILL LIVE**, and a request for one that is not gets no answer, since the
 * page asks again for the generation it now shows.
 */
function onMc(req: Extract<RunRequest, { kind: 'mc' }>): Promise<void> {
  const loaded = mcIn.has(req.target)
  const answered = answerMc(req)
  if (!loaded) return answered
  const before = mcTaken.gen === req.gen ? mcTaken.done : Promise.resolve()
  // A THROW IS THE LISTENER'S TO REPORT, through `answered`; the wait only needs to know it ended.
  mcTaken = { gen: req.gen, done: Promise.all([before, answered]).then(nothing, nothing) }
  return answered
}

const nothing = (): void => {}

async function answerMc(req: Extract<RunRequest, { kind: 'mc' }>): Promise<void> {
  if (live?.gen !== req.gen) return
  await runResult.posted
  const mc = await loadMcAndSay(req.target)
  if (mc === null) return
  const held = live?.gen === req.gen ? live : null
  if (held === null) return
  const { gen, target, listing } = req
  const input = held.session.clifInput()
  if (input === null) {
    const error = held.session.rxmStatus().reason
    ctx.postMessage({ kind: 'mc', gen, target, listing, code: null, error, trapped: false })
    return
  }
  try {
    const code = mc.machineCode(input, listing)
    ctx.postMessage({ kind: 'mc', gen, target, listing, code, error: null, trapped: false })
  } catch (e) {
    // A DECLINE IS THROWN AS ITS SENTENCE, A STRING; A TRAP IS AN `Error` (`WebAssembly.RuntimeError`), whose message
    // ("unreachable") says nothing of the program, so it must not read as the program's decline.
    const trapped = e instanceof Error
    const error = trapped ? e.message : String(e)
    ctx.postMessage({ kind: 'mc', gen, target, listing, code: null, error, trapped })
  }
}

/** The newest generation this worker has been asked for. */
let latest = 0

/** A run's `result` to come: a promise, and what settles it once `onCompile` has posted that `result`. */
type ResultToCome = { readonly gen: number; readonly posted: Promise<void>; readonly settle: () => void }

function resultToCome(gen: number): ResultToCome {
  let settle: () => void = () => {}
  const posted = new Promise<void>((resolve) => {
    settle = resolve
  })
  return { gen, posted, settle }
}

/**
 * The newest `compile`'s `result` to come: what a `clif` request waits on before it builds, so that a stepper asked for
 * at `compiled` records neither beside the run's first fills nor ahead of its `result`. **EACH `compile` REPLACES IT AS
 * IT STARTS**, so a superseded run, which posts no `result`, never holds a newer generation's request.
 */
let runResult = resultToCome(0)

/**
 * The ONE live session, with the generation that owns it: `claim.ts`'s `Occupant`, and what the worker keeps
 * beside it.
 *
 * EVERY SESSION TOUCH GOES THROUGH THIS BINDING, never through a captured reference. A recording
 * suspended at a yield can resume after its session has been freed; reading `live` each time means
 * it sees `null` (or a newer generation) and returns, instead of calling into a dangling handle and
 * raising "null pointer passed to rust" from a place no caller can see.
 *
 * The invariant §4.2 rests on is about the CARDINALITY of this binding, which is one: `claimLive` empties it before
 * anything else is built.
 */
type Live = {
  gen: number
  session: Session
  pinned: boolean
  /**
   * The CLIF stepper built from this session, with the listing it was built for, `null` while none is built: part of
   * this occupant, not a second one, since `dropLive` frees it with the session.
   */
  clif: { session: ClifHandle; listing: Listing } | null
  /** Live `asm` stepper and its config when `clif` + `x86-64` is active; freed with the session or on `dropAsm()`. */
  asm: { session: AsmHandle; config: AsmConfig } | null
}

let live: Live | null = null

/**
 * Each leg's epoch: 0 at a build and set by each `rewind`, and each `clif` request for the CLIF leg, to the page's
 * count of them, so that a reply or a request of an older epoch is told apart from the leg's now (the `rewind`
 * request, in `protocol.ts`'s `RunRequest`). **THE STREAM ENGINE READS THIS RECORD BY REFERENCE** (`StreamHost.epoch`),
 * so that the raise a `clif` request makes reaches the `fresh` that records its stepper.
 */
const epoch: Record<Leg, number> = perLeg(() => 0)

/**
 * The legs the live generation's last `result` posted, `null` before its first: what `keepDecided` keeps a decided
 * value from, across a rewind, and `keepInFlight` a leg in its first fill, which takes `rewoundFrom`'s before the first.
 */
let posted: ResultLegs | null = null
let asmSent = false
let lastAsmConfig: AsmConfig = DEFAULT_ASM_CONFIG

/**
 * Each leg's part as a rewind of a session found it before the generation's first `result`, else `null`. **READ BEFORE
 * THE CURSOR GOES BACK**, so that it is the part the leg stood at and not one of the fill the rewind records again:
 * with no `result` posted, a `result` posted while that fill records would otherwise read it mid-way.
 */
const rewoundFrom: HeldLegs = perLeg(() => null)

/** Each leg's part of a session's `result`, read off its cursor, or for CLIF/asm off the stepper beside it. */
const PART: { readonly [K in Leg]: (held: Live) => ResultLegs[K] } = {
  lambda: (held) => lambdaLeg(held.session),
  rxm: (held) => rxmLeg(held.session),
  tm: (held) => tmLeg(held.session),
  clif: (held) => (held.clif === null ? CLIF_ABSENT : clifPart(held.clif.session.status(), held.clif.session.value())),
  asm: (held) => (held.asm === null ? ASM_ABSENT : held.asm.session.part()),
}

/** `rewoundFrom`'s part for `leg`, read as `postResult` reads it. */
function holdPart<K extends Leg>(leg: K, held: Live): void {
  rewoundFrom[leg] = PART[leg](held)
}

function dropLive(): void {
  const held = live
  // NULLED BEFORE FREED, in that order. A suspended loop that wakes between the two must see `null`
  // rather than a freed handle.
  live = null
  // `free()` ITSELF MUST NOT BE ALLOWED TO THROW PAST THIS FUNCTION. Nulling `live` above already
  // does this function's whole job; a handle that cannot be freed is already unusable to every
  // caller, and the process-lifetime leak of one wasm session is bounded, not the kind of thing
  // worth trading for a throw here.
  //
  // THIS IS DEFENCE-IN-DEPTH, against a mechanism that turns a thrown session call into permanent
  // silence: a `&self` wasm call that aborts mid-flight (a stack overflow, say) leaves wasm-bindgen's
  // reentrancy borrow taken, so `free()` on that same session throws "attempted to take ownership of
  // Rust value while it was borrowed". The message handler's `catch` block (below) calls `dropLive()`
  // first thing on ANY thrown session call, specifically so a poisoned session cannot stay live; an
  // unguarded `free()` there would throw a second time, before the `worker-error` postMessage on the
  // next line ran, and the client would hear nothing — the exact silence that handler's own comment
  // says must not happen. `MAX_PRINT_DEPTH` in `session.rs` keeps ordinary input from poisoning a
  // session at all, which is what makes this path untested rather than merely defensive — there is
  // no honest way to make `free()` throw through normal input, and this function must still not
  // amplify the next mechanism that does.
  try {
    held?.session.free()
  } catch {
    /* See the comment above: a session that cannot be freed is already unusable. */
  }
  // A SESSION'S CLIF STEPPER IS A SECOND HANDLE, FREED AFTER IT UNDER THE SAME RULE AND IN ITS OWN `try`, so a session
  // that cannot be freed does not leak the stepper beside it.
  try {
    held?.clif?.session.free()
  } catch {
    /* As above. */
  }
  try {
    held?.asm?.session.free()
  } catch {
    /* As above. */
  }
}

/** Drop the live session's CLIF stepper, if it has one: nulled before freed, and freed in its own `try`, as above. */
function dropClif(): void {
  if (live === null) return
  const held = live.clif
  live.clif = null
  try {
    held?.session.free()
  } catch {
    /* As in `dropLive`: a stepper that cannot be freed is already unusable. */
  }
}

/** Drop the live session's asm stepper and Blink ownership before building the next or on error. */
function dropAsm(): void {
  if (live === null) return
  const held = live.asm
  live.asm = null
  try {
    held?.session.free()
  } catch {
    /* As in `dropLive`: a stepper that cannot be freed is already unusable. */
  }
}

/**
 * One macrotask, via `MessageChannel` rather than `setTimeout`.
 *
 * `queueMicrotask` would NOT do: a microtask runs before the message queue is drained, so a newer
 * request would never be seen and the abandon check could not fire — this needs a real macrotask.
 *
 * `setTimeout(r, 0)` IS A MACROTASK, BUT A CLAMPED ONE, and that is not a hypothetical cost here. HTML's
 * timer-nesting rule floors any `setTimeout` past nesting depth 5 to ~4 ms — in workers too — and a
 * yield happens every `RECORD_CHUNK` (256) steps, so a recording of any real length spends almost all
 * of it past depth 5. `MessageChannel`'s `postMessage` is a macrotask with no such floor — same
 * abandon-check semantics (the message queue still has to drain for it to fire), without paying HTML's
 * timer tax.
 */
const yieldToEventLoop = (): Promise<void> =>
  new Promise<void>((resolve) => {
    const channel = new MessageChannel()
    channel.port1.onmessage = () => resolve()
    channel.port2.postMessage(undefined)
  })

/**
 * The stream engine over the live session (`streams.ts`). **A CHUNK THAT THROWS DROPS WHAT THREW**: the CLIF/asm stepper
 * alone (`clifThrew` / `asmThrew`), or the session, as the listener's `catch` drops it (`fail`).
 */
const streams = new Streams({
  epoch,
  owns: (gen) => live?.gen === gen,
  post: (reply) => ctx.postMessage(reply),
  yieldToEventLoop,
  memory: () => wasm?.memory.buffer.byteLength ?? 0,
  result: (gen) => {
    if (live?.gen === gen) postResult(gen, live)
  },
  failed: (leg, gen, thrown) => {
    if (leg === 'clif') clifThrew(gen, thrown)
    else if (leg === 'asm') asmThrew(gen, thrown)
    else fail(gen, thrown)
  },
})

/** What `claimLive` touches on this thread: the module, the occupant, and the parts the last generation kept. */
const claim: Claim = {
  ready,
  dropLive,
  resetBooks: () => streams.reset(),
  forgetResult: () => {
    for (const leg of LEGS) rewoundFrom[leg] = null
    posted = null
    asmSent = false
  },
}

/** What each leg's recording steps: the session, and for CLIF/asm their dedicated steppers. */
type HandleOf = { [K in CopyLeg]: Session } & { clif: ClifHandle; asm: AsmHandle }

/** Each leg's pieces for the stream engine: a `Session`'s leg, or for CLIF/asm the session's stepper. */
const RECORDINGS: { readonly [K in Leg]: RecordLeg<K, HandleOf[K]> } = {
  // The λ leg's recording is what decides its value, where TM's and rxm's replay a run `compile` already finished,
  // whose recording costs history alone.
  lambda: {
    leg: 'lambda',
    handle: (gen) => liveHandle(live, gen),
    available: (s) => s.lambdaStatus().available,
    frame: (s) => s.lambdaState(FRAME_BYTES),
    bytes: LEG_FRAME_BYTES.lambda,
    step: (s) => s.stepLambda(),
    end: (s) => endOf(s.lambdaStatus().run),
    raise: (s) => s.raiseLambdaCap(EXTEND_STEPS),
    rewind: (s) => s.rewindLambda(),
    forget: (s, step) => s.forgetLambdaBefore(step),
  },
  rxm: {
    leg: 'rxm',
    handle: (gen) => liveHandle(live, gen),
    available: (s) => s.rxmStatus().available,
    frame: (s) => s.rxmState(RXM_WINDOW),
    bytes: LEG_FRAME_BYTES.rxm,
    step: (s) => s.stepRxm(),
    end: (s) => rxmRecordEnd(s.rxmStatus()),
    raise: (s) => s.raiseRxmCap(EXTEND_STEPS),
    rewind: (s) => s.rewindRxm(),
  },
  tm: {
    leg: 'tm',
    handle: (gen) => liveHandle(live, gen),
    available: (s) => s.tmStatus().available,
    frame: (s) => s.tmState(TM_RADIUS),
    bytes: LEG_FRAME_BYTES.tm,
    step: (s) => s.stepTm(),
    end: (s) => endOf(s.tmStatus().run),
    raise: (s) => s.raiseTmCap(EXTEND_STEPS, EXTEND_CELLS),
    rewind: (s) => s.rewindTm(),
  },
  // A STEPPER IS BUILT ONLY FROM A PROGRAM THE CLIF LEG CAN RUN, so a built one is available. Its cap counts
  // `EXTEND_STEPS` loop ticks rather than instructions, as the compiled program's own step cap does.
  clif: {
    leg: 'clif',
    handle: (gen) => (live?.gen === gen ? (live.clif?.session ?? null) : null),
    available: () => true,
    frame: (s) => s.state(CLIF_WINDOW),
    bytes: LEG_FRAME_BYTES.clif,
    step: (s) => s.step(),
    end: (s) => rxmRecordEnd(s.status()),
    raise: (s) => s.raiseCap(EXTEND_STEPS),
    rewind: (s) => s.rewind(),
  },
  asm: {
    leg: 'asm',
    handle: (gen) => (live?.gen === gen ? (live.asm?.session ?? null) : null),
    available: () => true,
    frame: (s) => s.state(),
    bytes: LEG_FRAME_BYTES.asm,
    step: (s) => s.step(),
    end: (s) => s.end(),
    raise: (s) => s.raise(),
    rewind: (s) => s.rewind(),
  },
}

/**
 * A declined λ leg's refusal, named as a source range — `null` for an available leg or one whose
 * refusal names no node. `sourceSpan` IS RESOLVED HERE because the handle cannot leave this thread; a
 * refusal that names a node the main thread cannot look up would highlight nothing.
 *
 * ONE EXPRESSION, not two written differently in two call sites: `onCompile`'s `compiled` message and
 * `lambdaLeg` below for the `result` message both call this, and the same fact computed two ways is
 * exactly the shape a future edit changes correctly in one place and not the other.
 */
function declinedSourceSpan(session: Session, status: LambdaStatus): Span | null {
  return status.available || status.node === null ? null : session.sourceSpan(status.node)
}

function lambdaLeg(session: Session): LambdaLeg {
  const status = session.lambdaStatus()
  if (!status.available) {
    return { status, state: null, value: null, declinedSpan: declinedSourceSpan(session, status) }
  }
  return {
    status,
    state: session.lambdaState(LAMBDA_BYTE_BUDGET),
    value: session.lambdaValue(),
    declinedSpan: null,
  }
}

function tmLeg(session: Session): TmLeg {
  const status = session.tmStatus()
  if (!status.available) return { status, value: null }
  return { status, value: session.tmValue() }
}

function rxmLeg(session: Session): RxmLeg {
  const status = session.rxmStatus()
  if (!status.available) return { status, value: null }
  return { status, value: session.rxmValue() }
}

/**
 * Post the live session's `result`, through `keepInFlight` so that a leg a rewind is recording again is not read
 * mid-fill, and `keepDecided` so that a value decided before a rewind is not taken away by the rewound cursor's
 * `Unfinished`, and keep what it posted as `posted`. The stream engine posts here (`StreamHost.result`), after a
 * build's or a CLIF pass's first fills and at a leg's end, `pinned` as the session's `compile` request carried a width.
 */
function postResult(gen: number, held: Live): void {
  const read: ResultLegs = {
    lambda: PART.lambda(held),
    rxm: PART.rxm(held),
    tm: PART.tm(held),
    // A STEPPER THAT THROWS AS IT IS READ COSTS THE `result` ITS STEPPER PART ALONE: the other legs ran.
    clif: clifRead(gen, () => PART.clif(held)) ?? CLIF_ABSENT,
    asm: asmRead(gen, () => PART.asm(held)) ?? ASM_ABSENT,
  }
  posted = keepDecided(posted, keepInFlight(posted ?? rewoundFrom, read, streams.filling()))
  asmSent = posted.asm.status.available
  ctx.postMessage({ kind: 'result', gen, legs: posted, pinned: held.pinned })
}

async function onCompile(req: Extract<RunRequest, { kind: 'compile' }>): Promise<void> {
  const result = resultToCome(req.gen)
  runResult = result
  await claimLive(claim)

  // `compile` RUNS THE WHOLE TM LEG and is one uninterruptible call. Off the main thread that can only
  // delay the next result; it can never block input, highlighting or linting.
  const { diagnostics, session } = compileSession(req.src, req.encoding, req.width ?? null) as CompileResult
  if (session === null) {
    ctx.postMessage({ kind: 'no-session', gen: req.gen, diagnostics })
    return
  }
  // Deliberate silence: a newer `compile` request landed while wasm's `compile` (uninterruptible) was in flight. This
  // session was never posted anywhere, so freeing it and returning is the whole cleanup.
  if (latest !== req.gen) {
    session.free()
    return
  }
  live = { gen: req.gen, session, pinned: req.width !== undefined, clif: null, asm: null }

  const lambda = session.lambdaStatus()
  const rxm = session.rxmStatus()
  const tm = session.tmStatus()
  const index = session.linkIndex(LAMBDA_BYTE_BUDGET)
  // GUARDED FOR `tmProgram`'s REASON BELOW: `rxmProgram` throws `RxmAbsent` for a program that does not lower.
  const rxmProgram = rxm.available ? session.rxmProgram() : null
  // GUARDED: `tmProgram` throws `TmAbsent` for a declined leg, and a throw lands in the listener's
  // `catch`, which drops the whole session.
  const tmProgram = tm.available ? session.tmProgram() : null
  // GUARDED FOR `tmProgram`'s REASON: `lambdaTree` throws for a declined λ leg.
  const lambdaTree = lambda.available ? session.lambdaTree(0, LAMBDA_TREE_NODES) : null
  // GUARDED FOR `tmProgram`'s REASON: each throws for its leg declined.
  const capped = { tm: tm.available && session.tmCompileCapped(), rxm: rxm.available && session.rxmCompileCapped() }
  // λ, THEN RXM, THEN TM (Plan 7 part 5 spec §5.4), `COPY_LEGS`' order, which is `LEG_NAME`'s less CLIF, which records
  // only while a CLIF view is shown. rxm is the cheapest leg per step, and TM's recording can run to its whole
  // `HISTORY_BYTES` before a leg after it starts; the λ leg stays first, since its recording is what decides its value.
  // `compiled` goes out with every leg's step 0 before any of them.
  await streams.build(req.gen, RECORDINGS, (first) =>
    ctx.postMessage(
      {
        kind: 'compiled',
        gen: req.gen,
        statuses: { lambda, rxm, tm, clif: clifCompileStatus(rxm, req.clif), asm: asmCompileStatus(rxm, req.asm) },
        programs: {
          rxm: rxmProgram === null ? null : { program: rxmProgram },
          // A COMPILE BUILDS NO CLIF LISTING: a CLIF view is handed one once its stepper is built.
          clif: null,
          tm: tmProgram === null ? null : { program: tmProgram, tapeNames: tapeNames() as string[] },
          asm: null,
        },
        capped,
        declinedSpan: declinedSourceSpan(session, lambda),
        linkIndex: index,
        first,
        lambdaTree,
      },
      // TRANSFERRED, NOT CLONED. `prog200`'s index is ~689 KB and the app rebuilds one on every 300 ms
      // typing pause; a structured clone would copy all of it. The buffers are dead on this side the
      // moment they are posted, which is correct — `index` is built fresh per compile and never re-read
      // here. `lambdaText` is a string and is cloned as usual; strings are not transferable.
      [
        index.lambdaSpanStart.buffer,
        index.lambdaSpanEnd.buffer,
        index.lambdaSpanClass.buffer,
        index.lambdaNodeStart.buffer,
        index.lambdaNodeEnd.buffer,
        index.lambdaNodeId.buffer,
        index.sourceNodeStart.buffer,
        index.sourceNodeEnd.buffer,
        index.sourceNodeId.buffer,
        index.tmOwner.buffer,
        index.rxmOwner.buffer,
        ...(lambdaTree === null ? [] : treeBuffers(lambdaTree)),
      ],
    ),
  )

  // Deliberate silence: superseded while recording ran. The generation that wanted this result is gone.
  if (live?.gen !== req.gen) return
  // THE BUILD'S `result` IS THE ENGINE'S, posted as the last first fill ends and before `build` resolves, so a `clif`
  // request that waits on `runResult` builds after it.
  result.settle()
  // AFTER THE RESULT, NOT BESIDE THE OTHER LEGS: nothing the other legs or the result do waits on CLIF/asm.
  await Promise.all([
    req.clif !== null ? recordClif(req.gen, 0, req.clif) : undefined,
    req.asm !== null ? recordAsm(req.gen, 0, req.asm) : undefined,
  ])
}

/**
 * The live session, when it is still `gen`'s and the CLIF leg still at epoch `at`; else `null`, and the CLIF pass that
 * asks has been replaced: by a newer run, which dropped this session, or by a newer CLIF request.
 */
function clifOwner(gen: number, at: number): Live | null {
  return live?.gen === gen && epoch.clif === at ? live : null
}

/**
 * The CLIF pass: load `pkg-clif`, build a stepper of `listing` from the live session's `clifInput()`, post the
 * listing, and record the leg from step 0 under `epoch`: the engine posts the `result` that carries its part as the
 * fill ends, while the leg is still this request's.
 *
 * **EVERY AWAIT IS FOLLOWED BY `clifOwner`**, since a newer run or CLIF request can be dispatched at any of them: a
 * pass that went on would build from, and record into, a generation it does not own. **A LOAD OR A BUILD THAT FAILS
 * POSTS ITS TEXT, NOT A `worker-error`**, which would drop a session whose other legs ran.
 */
async function recordClif(gen: number, epoch: number, listing: Listing): Promise<void> {
  const clif = await loadClifAndSay()
  if (clif === null) return
  const held = clifOwner(gen, epoch)
  if (held === null) return
  const input = held.session.clifInput()
  if (input === null) {
    ctx.postMessage({ kind: 'clif-listing', gen, epoch, listing: null, error: held.session.rxmStatus().reason })
    return
  }
  let stepper: ClifHandle
  try {
    stepper = new clif.ClifSession(input, listing)
  } catch (e) {
    // `ClifSession` throws its sentence as a string, not an `Error`.
    ctx.postMessage({ kind: 'clif-listing', gen, epoch, listing: null, error: String(e) })
    return
  }
  held.clif = { session: stepper, listing }
  const rows = clifRead(gen, () => stepper.listing())
  if (rows === null) return
  ctx.postMessage({ kind: 'clif-listing', gen, epoch, listing: rows, level: listing, error: null })
  await clifRecorded(gen, () => streams.fresh(gen, RECORDINGS.clif, epoch))
}

/**
 * `record`, a recording of generation `gen`'s CLIF leg, or `null` once its stepper has thrown, which `clifThrew` is
 * then told.
 */
async function clifRecorded<T>(gen: number, record: () => Promise<T>): Promise<T | null> {
  try {
    return await record()
  } catch (e) {
    clifThrew(gen, e)
    return null
  }
}

/** `clifRecorded` for a `read` of generation `gen`'s CLIF stepper that records nothing: its listing, or its part. */
function clifRead<T>(gen: number, read: () => T): T | null {
  try {
    return read()
  } catch (e) {
    clifThrew(gen, e)
    return null
  }
}

/**
 * Generation `gen`'s CLIF stepper threw `thrown`. **A STEPPER THAT THROWS IS DROPPED, AND THE CLIF VIEW SAYS WHY**, as
 * for a build that fails: left to the listener's `catch`, the throw would be a `worker-error`, which drops a session
 * whose other legs ran. **EVERY CALL ON A STEPPER BUT ITS `free` IS MADE UNDER `clifRecorded` OR `clifRead`**, or in
 * one of the engine's chunks, whose throw the engine hands to `StreamHost.failed`, so no call on one reaches that
 * `catch`. **ITS PART OF THE LAST `result` GOES WITH IT**, as for a `clif` request: a `result` read while the leg is
 * in its first fill keeps the leg's last part (`keepInFlight`), which would say the stepper dropped here is running.
 */
function clifThrew(gen: number, thrown: unknown): void {
  dropClif()
  if (posted !== null) posted = { ...posted, clif: CLIF_ABSENT }
  const error = thrown instanceof Error ? thrown.message : String(thrown)
  ctx.postMessage({ kind: 'clif-listing', gen, epoch: epoch.clif, listing: null, error })
}

/**
 * `pkg-clif`, loaded or already in, said to the page as a `clif-load`; `null` once a failure is said. **A FAILURE IS
 * CAUGHT HERE, NEVER THROWN**: the listener's `catch` would make it a `worker-error`, which drops the session.
 */
async function loadClifAndSay(): Promise<ClifModule | null> {
  // **A LOAD THAT FETCHES SAYS SO AS IT STARTS**, so the page says it is loading only while one is under way.
  if (!clifIn) ctx.postMessage({ kind: 'clif-load', state: 'loading' })
  let clif: ClifModule
  try {
    clif = await loadClif()
  } catch (e) {
    ctx.postMessage({ kind: 'clif-load', state: 'failed', error: String(e) })
    return null
  }
  clifIn = true
  ctx.postMessage({ kind: 'clif-load', state: 'ready' })
  return clif
}

/** Whether `pkg-clif` is in, after which a load fetches nothing and says nothing of loading. */
let clifIn = false

/**
 * Build generation `gen`'s CLIF stepper again for another listing, or drop it (the request's doc in `protocol.ts`).
 * **THE EPOCH IS RAISED AND THE STEPPER DROPPED AT ONCE**, so the engine's stream on the old stepper stops at its
 * next chunk, and a request of the new epoch finds nothing to step until `fresh` records the new one. **THE BUILD WAITS
 * FOR THE RUN'S `result`**, and `runResult` is that run's while its session is live: the next `compile` replaces it
 * and drops the session before this thread reads another request. **AND FOR THE GENERATION'S `mc` REQUESTS TAKEN
 * BEFORE IT** (`onMc`).
 */
async function onClif(req: Extract<RunRequest, { kind: 'clif' }>): Promise<void> {
  if (live?.gen !== req.gen || req.epoch <= epoch.clif) return
  epoch.clif = req.epoch
  dropClif()
  // THE PART THE LAST `result` POSTED IS THE OLD STEPPER'S, and `keepDecided` would answer the new stepper's unfinished
  // fill with it: another listing's end, and its count of steps.
  if (posted !== null) posted = { ...posted, clif: CLIF_ABSENT }
  if (req.listing === null) return
  // READ NOW, as the request is taken: the `mc` requests the page posted before this one, ahead of a listing switch.
  const mcBefore = mcTaken.gen === req.gen ? mcTaken.done : null
  await runResult.posted
  if (mcBefore !== null) await mcBefore
  await recordClif(req.gen, req.epoch, req.listing)
}

function asmOwner(gen: number, at: number): Live | null {
  return live?.gen === gen && epoch.asm === at ? live : null
}

function failAsmListing(gen: number, at: number, config: AsmConfig, held: Live | null, error: string): void {
  ctx.postMessage({ kind: 'asm-listing', gen, epoch: at, listing: null, config, executable: false, error })
  if (posted !== null) posted = { ...posted, asm: ASM_ABSENT }
  if (asmSent && held !== null && live === held) postResult(gen, held)
}

/**
 * Build and record the `asm` leg for `config` under epoch `at`: `arm64` loads `pkg-mc-arm64` alone and emits a
 * non-executable listing; `x86-64` loads Blink + `pkg-mc-x86-64`, disposes any prior stepper before claiming the
 * shared Blink bridge, and records from step 0.
 */
async function recordAsm(gen: number, at: number, config: AsmConfig): Promise<void> {
  const initialHeld = asmOwner(gen, at)
  if (initialHeld === null) return
  lastAsmConfig = config
  if (config.emitter !== 'clif') {
    failAsmListing(gen, at, config, initialHeld, ASM_COPY.llvmTooltip)
    return
  }
  const loaded = await loadAsmAndSay(config.target)
  if (loaded === null) return
  const held = asmOwner(gen, at)
  if (held === null) return
  const input = held.session.clifInput()
  if (input === null) {
    failAsmListing(gen, at, config, held, held.session.rxmStatus().reason)
    return
  }
  if (config.target === 'arm64') {
    let listing: McListing
    try {
      listing = loaded.mc.machineCode(input, config.listing)
    } catch (e) {
      failAsmListing(gen, at, config, held, e instanceof Error ? e.message : String(e))
      return
    }
    ctx.postMessage({ kind: 'asm-listing', gen, epoch: at, listing, config, executable: false, error: null })
    if (posted !== null) posted = { ...posted, asm: ASM_ABSENT }
    if (asmSent) postResult(gen, held)
    return
  }
  const mc = loaded.mc as McX86Module
  const blink = loaded.blink
  if (blink === null) return
  let exec: McExecutable
  try {
    exec = mc.machineCodeExecutable(input, config.listing)
  } catch (e) {
    failAsmListing(gen, at, config, held, e instanceof Error ? e.message : String(e))
    return
  }
  // Free any prior stepper before claiming Blink so two AsmSteppers never share the C callback bridge.
  dropAsm()
  const makeRuntime = (): NativeRuntimeLike => new mc.NativeRuntime(input, exec.safe_depth)
  let runtime: NativeRuntimeLike | null = null
  let stepper: AsmStepper
  try {
    runtime = makeRuntime()
    stepper = await AsmStepper.create(blink, exec, runtime)
  } catch (e) {
    try {
      runtime?.free?.()
    } catch {
      /* Ignore cleanup error after a failed stepper construction. */
    }
    const still = asmOwner(gen, at)
    if (still !== null) failAsmListing(gen, at, config, still, e instanceof Error ? e.message : String(e))
    return
  }
  if (asmOwner(gen, at) === null) {
    try {
      stepper.dispose()
    } catch {
      /* Ignore cleanup error for a superseded stepper. */
    }
    return
  }
  held.asm = { session: new AsmSession(stepper, makeRuntime), config }
  ctx.postMessage({
    kind: 'asm-listing',
    gen,
    epoch: at,
    listing: exec.listing,
    config,
    executable: true,
    error: null,
  })
  await asmRecorded(gen, () => streams.fresh(gen, RECORDINGS.asm, at))
}

async function asmRecorded<T>(gen: number, record: () => Promise<T>): Promise<T | null> {
  try {
    return await record()
  } catch (e) {
    asmThrew(gen, e)
    return null
  }
}

function asmRead<T>(gen: number, read: () => T): T | null {
  try {
    return read()
  } catch (e) {
    asmThrew(gen, e)
    return null
  }
}

/** Isolate any `asm` stepper failure to `AsmPane`, clearing only `live.asm` and `posted.asm`. */
function asmThrew(gen: number, thrown: unknown): void {
  const config = live?.asm?.config ?? lastAsmConfig
  dropAsm()
  if (posted !== null) posted = { ...posted, asm: ASM_ABSENT }
  const error = thrown instanceof Error ? thrown.message : String(thrown)
  ctx.postMessage({ kind: 'asm-listing', gen, epoch: epoch.asm, listing: null, config, executable: false, error })
}

/** Rebuild or drop `live.asm` for `req.config`, bumping `epoch.asm` and freeing the old stepper synchronously. */
async function onAsm(req: Extract<RunRequest, { kind: 'asm' }>): Promise<void> {
  if (live?.gen !== req.gen || req.epoch <= epoch.asm) return
  epoch.asm = req.epoch
  dropAsm()
  if (posted !== null) posted = { ...posted, asm: ASM_ABSENT }
  if (req.config === null) return
  lastAsmConfig = req.config
  await runResult.posted
  await recordAsm(req.gen, req.epoch, req.config)
}

/**
 * `call`, an engine request for `leg`, **UNDER `clifRead`/`asmRead` FOR STEPPERS**: a head or `continue` can raise
 * the stepper's cap, and an unguarded throw would drop a session whose other legs ran.
 */
function onEngine(gen: number, leg: Leg, call: () => void): void {
  if (leg === 'clif') clifRead(gen, call)
  else if (leg === 'asm') asmRead(gen, call)
  else call()
}

/**
 * Where the page's play head is for one leg (hidden-recording spec §5.2, §5.7): what pauses and resumes the leg's
 * recording ahead of it, and what lets it play past its cap while a view shows it.
 */
function onHead(req: Extract<RunRequest, { kind: 'head' }>): void {
  const at = { step: req.step, playing: req.playing, shown: req.shown, oldest: req.oldest }
  onEngine(req.gen, req.leg, () => streams.head(req.gen, req.leg, req.epoch, at))
}

/**
 * `continue` (spec §5.2): a capped leg's cap raised once and the leg back to following its head. **IT POSTS NOTHING
 * ITSELF**: a leg it records on posts its frames, and a `result` at its next end.
 */
function onExtend(req: Extract<RunRequest, { kind: 'extend' }>): void {
  onEngine(req.gen, req.leg, () => streams.continue(req.gen, req.leg, req.epoch))
}

/** ⏭, or a link's position at `to` (spec §5.2): the leg records on to its end, its cap or `to`, paced to its head. */
function onRun(req: Extract<RunRequest, { kind: 'run' }>): void {
  onEngine(req.gen, req.leg, () => streams.run(req.gen, req.leg, req.epoch, req.to))
}

/** End a leg's `run` where it got to: the leg follows its head again (spec §5.1). */
function onStop(req: Extract<RunRequest, { kind: 'stop' }>): void {
  onEngine(req.gen, req.leg, () => streams.stop(req.gen, req.leg, req.epoch))
}

/**
 * Take one leg back to step 0 and record its first fill again, under the epoch the request carries (hidden-recording
 * spec §5.4): the `rewind` the page posts when ↺ finds the leg's step 0 dropped from its ring. The part a session's leg
 * stood at is held first when its generation has posted no `result`.
 *
 * **A STALE GENERATION, A CLIF LEG WITH NO STEPPER, OR A LEG THAT DID NOT COMPILE ANSWERS NOTHING**, the questions
 * the leg's `handle` and `available` ask: a `Session`'s rewind throws for an absent leg, and a throw drops the session.
 * **NOR DOES AN EPOCH NO NEWER THAN THE LEG'S**, whose frames the page could not tell from the fill they replaced.
 *
 * **NO `result` OF ITS OWN** (spec §5.2): one posted while its fill records keeps the leg's last part, read first if
 * none was posted (`keepInFlight`), then its decided value.
 */
async function onRewind(req: Extract<RunRequest, { kind: 'rewind' }>): Promise<void> {
  const rewound = () =>
    streams.rewind(req.gen, req.leg, req.epoch, () => {
      if (posted === null && live !== null) holdPart(req.leg, live)
    })
  if (req.leg === 'clif') await clifRecorded(req.gen, rewound)
  else if (req.leg === 'asm') await asmRecorded(req.gen, rewound)
  else await rewound()
}

/**
 * Answer one `lambda-tree` request, synchronously, between record chunks (Plan 7 part 4 spec §4.1).
 *
 * **NOT A CLAIM ON `latest`.** A tree is a question about what a `compile` built, not a new build, so it supersedes
 * nothing; a request for a generation that is no longer live is dropped, as a stale record loop's frames are.
 *
 * **A DECLINED λ LEG IS ASKED NOTHING.** `Session.lambdaTree` throws for an absent leg, and a throw here
 * lands in the listener's `catch`, which drops the whole session — a λ view on a TM-only program would
 * kill that program's TM leg. The view never asks for such a leg, since it has no frames; this guard is
 * what makes that true rather than merely usual.
 *
 * THE COLUMNS ARE TRANSFERRED, not cloned: `tree_to_js` copies each out of wasm memory into its own
 * `ArrayBuffer`, which nothing here reads again.
 */
function onLambdaTree(req: Extract<RunRequest, { kind: 'lambda-tree' }>): void {
  const held = liveHandle(live, req.gen)
  if (held === null || !held.lambdaStatus().available) return
  const tree = held.lambdaTree(req.step, req.budget)
  ctx.postMessage({ kind: 'lambda-tree', gen: req.gen, tree }, treeBuffers(tree))
}

/** A tree's columns, which a post transfers: `tree_to_js` copies each into its own buffer, which nothing here reads. */
function treeBuffers(tree: LambdaTreeWire): Transferable[] {
  return [tree.kind.buffer, tree.left.buffer, tree.right.buffer, tree.name.buffer, tree.hint.buffer, tree.link.buffer]
}

ctx.addEventListener('message', async (e: MessageEvent<RunRequest>) => {
  const req = e.data
  try {
    // A `switch` ENDING IN `unhandled`: a request kind with no case is a type error here, where it would
    // otherwise fall off the end and be dropped with no reply and `tsc` green — which is where a new
    // leg's requests arrive (Plan 7 part 5's spec, amendment 8).
    switch (req.kind) {
      case 'compile':
        latest = req.gen
        await onCompile(req)
        break
      case 'head':
        onHead(req)
        break
      case 'extend':
        onExtend(req)
        break
      case 'rewind':
        await onRewind(req)
        break
      case 'run':
        onRun(req)
        break
      case 'stop':
        onStop(req)
        break
      case 'lambda-tree':
        onLambdaTree(req)
        break
      case 'clif-load':
        await loadClifAndSay()
        break
      case 'clif':
        await onClif(req)
        break
      case 'mc-load':
        await loadMcAndSay(req.target)
        break
      case 'mc':
        await onMc(req)
        break
      case 'asm-load':
        await loadAsmAndSay(req.target)
        break
      case 'asm':
        await onAsm(req)
        break
      default:
        unhandled(req)
    }
  } catch (err) {
    // A THROWN SESSION CALL MUST NOT BECOME SILENCE. Every wasm entry point is fallible at the
    // binding layer (`to_value` can fail even where `session.rs` cannot), so this is a
    // structural guarantee rather than a guard on the few call sites currently known to throw. The
    // session may have thrown mid-record, so it must not stay live.
    fail('gen' in req ? req.gen : latest, err)
  }
})

/** A thrown session call: the session dropped first, so that it cannot stay live, then a `worker-error` says so. */
function fail(gen: number, thrown: unknown): void {
  dropLive()
  ctx.postMessage({ kind: 'worker-error', gen, message: thrown instanceof Error ? thrown.message : String(thrown) })
}
