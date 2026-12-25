/**
 * The worker that owns the `Session` and every keyed leg built from it: Core and λ are compiled once per edit, and rxm,
 * TM, CLIF, asm and LLVM legs are built over them, and dropped, as the page asks.
 *
 * THE HANDLE CANNOT LEAVE THIS THREAD. `Session` is an opaque wasm-bindgen object with no serialized
 * form, so the worker owns it and answers questions about it rather than handing it over. That is
 * also why `captureClasses`, `encodings` and `tokenClasses`, free functions that take no session, are
 * called straight through on the main thread: there is nothing for a worker to own, and a round trip
 * to reach one would be lag bought for nothing.
 *
 * THE SESSION OUTLIVES ITS MESSAGE: `[continue]` needs it alive to resume, and a leg ensured later is built over its
 * Core. Exactly one is live at a time and it is freed BEFORE the next compile, which makes a window with two sessions
 * alive strictly zero rather than merely bounded.
 *
 * **`claimLive` (`claim.ts`) RUNS AT THE TOP OF EVERY `compile`**, the one request that builds a session, so this
 * thread owns one at a time (design §4.2): the property §4.2 names as the reason decision 3 (one worker per session) is
 * safe.
 *
 * **ONE SESSION, PLUS THE STEPPERS BUILT FROM IT AND DROPPED WITH IT**, one per CLIF key and one per x86-64 asm key.
 * They live on `live`, are freed with the session or as their leg is dropped or ensured again, and are built only for a
 * leg the page shows, once the run's other legs have posted their `result`. `pkg-clif` is loaded when the page asks,
 * for a stepper or on intent, and never before.
 *
 * **LOGIC PUT HERE IS INVISIBLE TO THE COVERAGE GATE** — `vite.config.ts` excludes this module from
 * the `include` set for a measured instrumentation reason (v8 coverage does not attach to a dedicated
 * worker's context), so a new untested branch in this file moves none of the four numbers. That is
 * why the order a build runs in is `claim.ts`'s and `streams.ts`'s, and only the wasm calls and the
 * state they touch live here.
 *
 * Section and decision citations here are the 5d-i design's unless they name another.
 */
import init, { type InitOutput, parseFlags, tapeNames } from '../../pkg/redextape_wasm.js'
import type { McExecutable } from '../bindings/McExecutable'
import {
  AsmStepper,
  type BlinkFactory,
  BlinkPool,
  type BlinkRawModule,
  hasBlinkBridge,
  type NativeRuntimeLike,
} from './asm-exec'
import { type AsmHandle, AsmSession } from './asm-session'
import { ASM_COPY, type AsmConfig } from './asm-view'
import { type Claim, claimLive, liveHandle } from './claim'
import {
  type ClifHandle,
  type ClifModule,
  clifLoader,
  type LlvmModule,
  type McModule,
  type McX86Module,
} from './clif-loader'
import { LAMBDA_KEY, type LegKey, legOfKey } from './flag-keys'
import { unhandled } from './legs'
import type { LinkIndexWire } from './link'
import type {
  HeldLegs,
  LambdaLeg,
  LambdaTreeWire,
  Leg,
  LegFrame,
  LegProgram,
  LegStatus,
  LegWant,
  Listing,
  McTarget,
  ResultLegs,
  RunReply,
  RunRequest,
  RxmLeg,
  TmCompiled,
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

/** Raw `Session.baseLinkIndex` shape emitted by `redextape-wasm`. */
type RawLinkIndexWire = Omit<LinkIndexWire, 'tmOwners' | 'rxmOwners'> & {
  tmOwner: Int32Array
  rxmOwner: Int32Array
}

/** Structured outcome returned by `redextape-wasm`'s `parseFlags`. */
type ParsedFlagsOk = {
  readonly ok: true
  readonly key: LegKey
  readonly rxm_key: LegKey
  readonly opt_bits: number
  readonly encoding: string | null
  readonly field_width: number | null
  readonly cranelift: 'none' | 'speed'
  readonly target: McTarget
}
type ParsedFlagsErr = {
  readonly ok: false
  readonly kind: string
  readonly token?: string
  readonly flag?: string
  readonly value?: string
  readonly first?: string
  readonly second?: string
  readonly view?: string
  readonly encoding?: string | null
}
type ParsedViewFlags = ParsedFlagsOk | ParsedFlagsErr

/**
 * The wasm-bindgen `Session`, described structurally — `pkg`'s generated declarations type every
 * marshalled return as `any`, so the shapes have to be asserted somewhere, and once is here.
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
  ensureRxmFor(view: string, flagsLine: string): string
  ensureTm(flagsLine: string): string
  dropRxm(key: string): void
  dropTm(key: string): void
  rxmOwnerFor(key: string): Int32Array
  tmOwnerFor(key: string): Int32Array
  tmStatusFor(key: string): TmStatus
  tmCompileCappedFor(key: string): boolean
  tmProgramFor(key: string): TmProgram
  tmStateFor(key: string, radius: number): TmState
  stepTmFor(key: string): boolean
  raiseTmCapFor(key: string, extraSteps: number, extraCells: number): void
  rewindTmFor(key: string): void
  tmValueFor(key: string): Decoded
  rxmStatusFor(key: string): RxmStatus
  rxmCompileCappedFor(key: string): boolean
  rxmProgramFor(key: string): RxmProgram
  rxmStateFor(key: string, window: RxmWindow): RxmState
  stepRxmFor(key: string): boolean
  raiseRxmCapFor(key: string, extraSteps: number): void
  rewindRxmFor(key: string): void
  rxmValueFor(key: string): Decoded
  loweredCurried(): boolean
  sourceSpan(node: number): Span | null
  baseLinkIndex(byteBudget: number): RawLinkIndexWire
  /**
   * What a CLIF, asm or LLVM build reads of an rxm leg: its program, its type, compile's rxm caps and the program's
   * language, or `null` for a program that did not lower. **`unknown`**: only those packages' own exports read it.
   */
  clifInputFor(key: string): unknown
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

/**
 * Pool of Emscripten Blink module instances: each concurrent x86-64 `AsmStepper` claims one module because Blink's C
 * globals hold one callback pair per module (`asm-exec.ts`'s `blinkBridges`).
 */
const blinkPool = new BlinkPool()

/**
 * Load Blink's factory lazily and instantiate one initial module so `asm-load` surfaces wasm fetch failures before
 * posting `'ready'`, while caching the factory so additional concurrent x86-64 legs instantiate fresh modules on demand.
 * Literal specifier so the licence scan and bundler chunking see it statically.
 */
const loadBlink = clifLoader<BlinkFactory>(async () => {
  const mod = await import('../vendor/blink/blinkenlib.js')
  const factory: BlinkFactory = mod.default
  const first = await blinkPool.acquire(factory)
  blinkPool.setFactory(factory)
  blinkPool.release(first)
  return factory
})

/** Targets whose asm packages are ready (`x86-64` includes Blink). */
const asmIn = new Set<McTarget>()
const asmLoading: Partial<Record<McTarget, Promise<AsmLoaded | null>>> = {}

type AsmLoaded = { readonly mc: McModule; readonly blink: BlinkFactory | null }

/**
 * Load asm packages for `target` and post `asm-load`, deduplicating concurrent callers so two x86-64 wants on the same
 * compile emit one `loading` and one `ready`. `arm64` loads `pkg-mc-arm64` alone and never touches `loadBlink()`.
 */
function loadAsmAndSay(target: McTarget): Promise<AsmLoaded | null> {
  const pending = asmLoading[target]
  if (pending !== undefined) return pending
  const job = (async (): Promise<AsmLoaded | null> => {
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
  })().finally(() => {
    delete asmLoading[target]
  })
  asmLoading[target] = job
  return job
}

/**
 * `pkg-llvm`, loaded the first time the page asks for it, and kept once it loads. A literal specifier, as `loadClif`'s.
 */
const loadLlvm = clifLoader<LlvmModule>(async () => {
  const llvm = await import('../../pkg-llvm/redextape_llvm_wasm.js')
  await llvm.default()
  return llvm
})

/** Whether `pkg-llvm` is in, after which a load fetches nothing and says nothing of loading. */
let llvmIn = false

/** `pkg-llvm`, loaded or already in, said to the page as an `llvm-load`: `loadAsmAndSay`'s twin. */
async function loadLlvmAndSay(): Promise<LlvmModule | null> {
  if (!llvmIn) ctx.postMessage({ kind: 'llvm-load', state: 'loading' })
  let llvm: LlvmModule
  try {
    llvm = await loadLlvm()
  } catch (e) {
    ctx.postMessage({ kind: 'llvm-load', state: 'failed', error: String(e) })
    return null
  }
  llvmIn = true
  ctx.postMessage({ kind: 'llvm-load', state: 'ready' })
  return llvm
}

/** Consumer identifier retained in `Live.rxmRefs`; `llvm:<rxmKey>` is prefixed so it never collides with an `rxm` view. */
type RxConsumerKey = string

/**
 * The ONE live session, with the generation that owns it: `claim.ts`'s `Occupant`, and what is kept beside it.
 *
 * EVERY SESSION TOUCH GOES THROUGH THIS BINDING, never through a reference captured before an `await` and not checked
 * against it since. A recording suspended at a yield can resume after its session has been freed; reading `live` each
 * time means it sees `null` (or a newer generation) and returns, instead of calling into a dangling handle and raising
 * "null pointer passed to rust" from a place no caller can see.
 *
 * The invariant §4.2 rests on is about the CARDINALITY of this binding, which is one: `claimLive` empties it before
 * anything else is built. The steppers are part of this occupant, not further ones: `dropLive` frees them with it.
 */
type Live = {
  gen: number
  session: Session
  /** TM keys compiled or ensured with a pinned field width. */
  pinnedTmKeys: Set<LegKey>
  /** Active `rxm` view leg keys. */
  rxmKeys: Set<LegKey>
  /** Active `tm` view leg keys. */
  tmKeys: Set<LegKey>
  /** Live CLIF steppers keyed by canonical `clif:<optHex>:<cranelift>` LegKey. */
  clif: Map<LegKey, { session: ClifHandle; listing: Listing; rxmKey: LegKey }>
  /** Live x86-64 asm steppers keyed by canonical `asm:<optHex>:<cranelift>:<target>` LegKey. */
  asm: Map<LegKey, { session: AsmHandle; config: AsmConfig; rxmKey: LegKey; blink: BlinkRawModule }>
  /** Last known `AsmConfig` per `asm` key so `asmThrew` preserves the config even after the stepper is dropped. */
  asmConfigs: Map<LegKey, AsmConfig>
  /** `clif` keys currently absent/failed that still report `CLIF_ABSENT` in `result.legs`. */
  clifAbsent: Set<LegKey>
  /** `asm` keys currently non-executable/failed that still report `ASM_ABSENT` in `result.legs`. */
  asmAbsent: Set<LegKey>
  /** Backing `rxm:<optHex>` lowering refcounts across `rxm`, `clif`, `asm`, and `llvm` consumers. */
  rxmRefs: Map<LegKey, Set<RxConsumerKey>>
  /** Reverse map from consumer key to its retained backing `rxm:<optHex>` key. */
  consumerRxm: Map<RxConsumerKey, LegKey>
  /** Monotonic token per leg key so dropped/re-ensured async builds at the same epoch cannot race. */
  legTokens: Map<LegKey, number>
  /** Whether the last `result` named an asm run since dropped, so that a listing with no run posts one without it. */
  hadExecAsm: boolean
}

let live: Live | null = null
/** The newest generation this worker has been asked for. */
let latest = 0
let nextLegToken = 0

/** A run's `result` to come: settled once `onCompile` posts its build `result`. */
type ResultToCome = { readonly gen: number; readonly posted: Promise<void>; readonly settle: () => void }

function resultToCome(gen: number): ResultToCome {
  let settle: () => void = () => {}
  const posted = new Promise<void>((resolve) => {
    settle = resolve
  })
  return { gen, posted, settle }
}

/**
 * The newest `compile`'s `result` to come: what a CLIF, asm or LLVM build waits on, so that a leg asked for
 * at `compiled` records neither beside the run's first fills nor ahead of its `result`. **EACH `compile` REPLACES IT AS
 * IT STARTS**, so a superseded run, which posts no `result`, never holds a newer generation's request.
 */
let runResult = resultToCome(0)

/**
 * Each leg key's epoch: 0 at a build and set by each `rewind` and each `ensure-leg` to the page's count of them, so
 * that a reply or a request of an older epoch is told apart from the leg's now (the `rewind` request, in
 * `protocol.ts`'s `RunRequest`). **THE STREAM ENGINE ASKS FOR IT EACH TIME IT NEEDS IT** (`StreamHost.epoch`), so that
 * a raise made here reaches the `fresh` it replaces, which then owes no `result`, and the one that follows it.
 */
const epoch = new Map<LegKey, number>()

/**
 * The legs the live generation's last `result` posted, `null` before its first: what `keepDecided` keeps a decided
 * value from, across a rewind, and `keepInFlight` a leg in its first fill, which takes `heldParts`'s before the first.
 */
let posted: ResultLegs | null = null
const asmSent = new Set<LegKey>()

/**
 * Each leg's part as the request found it that took the leg back to step 0 before the generation's first `result`, for
 * that `result` to post. **KEPT WHILE THE FILL THAT FOLLOWS GOES ON**, whose part a second request would find mid-way.
 */
const heldParts: HeldLegs = {}

function epochOf(key: LegKey): number {
  return epoch.get(key) ?? 0
}

function acquireRxmRef(held: Live, rxmKey: LegKey, consumer: RxConsumerKey): void {
  const prev = held.consumerRxm.get(consumer)
  if (prev !== undefined && prev !== rxmKey) releaseRxmRef(held, consumer)
  held.consumerRxm.set(consumer, rxmKey)
  let set = held.rxmRefs.get(rxmKey)
  if (set === undefined) {
    set = new Set()
    held.rxmRefs.set(rxmKey, set)
  }
  set.add(consumer)
}

function releaseRxmRef(held: Live, consumer: RxConsumerKey): void {
  const rxmKey = held.consumerRxm.get(consumer)
  if (rxmKey === undefined) return
  held.consumerRxm.delete(consumer)
  const set = held.rxmRefs.get(rxmKey)
  if (set === undefined) return
  set.delete(consumer)
  if (set.size === 0) {
    held.rxmRefs.delete(rxmKey)
    try {
      held.session.dropRxm(rxmKey)
    } catch {
      /* Never let cleanup errors stop releasing other legs. */
    }
  }
}

function formatParsedError(parsed: ParsedFlagsErr): string {
  switch (parsed.kind) {
    case 'TooLong':
      return 'flags line is too long'
    case 'Unknown':
      return `unknown flag ${JSON.stringify(parsed.token ?? '')}`
    case 'MissingValue':
      return `missing value for ${parsed.flag ?? ''}`
    case 'BadValue':
      return `bad value ${JSON.stringify(parsed.value ?? '')} for ${parsed.flag ?? ''}`
    case 'Repeated':
      return `flag ${parsed.flag ?? ''} repeated`
    case 'Conflict':
      return `flags ${parsed.first ?? ''} and ${parsed.second ?? ''} conflict`
    case 'NotTaken':
      return `flag ${parsed.flag ?? ''} is not accepted by view ${JSON.stringify(parsed.view ?? '')}`
    case 'NotWithEncoding':
      return (parsed.encoding ?? null) === null
        ? `flag ${parsed.flag ?? ''} is not accepted without an encoding that takes it`
        : `flag ${parsed.flag ?? ''} is not accepted with encoding ${JSON.stringify(parsed.encoding)}`
    default:
      return `unknown view ${JSON.stringify(parsed.view ?? '')}`
  }
}

function asmConfigOf(parsed: ParsedFlagsOk, want: LegWant): AsmConfig {
  return {
    emitter: want.emitter ?? 'clif',
    target: parsed.target,
    listing: parsed.cranelift === 'speed' ? 'optimized' : 'as-built',
  }
}

/** Drop `key`'s CLIF stepper, if it has one: off `live` before it is freed, and freed in its own `try`, as below. */
function dropClif(key: LegKey): void {
  if (live === null) return
  const held = live.clif.get(key)
  live.clif.delete(key)
  try {
    held?.session.free()
  } catch {
    /* A stepper that cannot be freed is already unusable. */
  }
}

/** Drop `key`'s asm stepper and give its Blink module back to the pool, before building the next or on error. */
function dropAsm(key: LegKey): void {
  if (live === null) return
  const held = live.asm.get(key)
  live.asm.delete(key)
  if (held === undefined) return
  try {
    held.session.free()
    blinkPool.release(held.blink)
  } catch {
    /* Only return Blink modules whose stepper disposed cleanly. */
  }
}

function dropLive(): void {
  const held = live
  // NULLED BEFORE FREED, in that order. A suspended loop that wakes between the two must see `null`
  // rather than a freed handle.
  live = null
  if (held === null) return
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
    held.session.free()
  } catch {
    /* See the comment above: a session that cannot be freed is already unusable. */
  }
  // A SESSION'S STEPPERS ARE HANDLES OF THEIR OWN, FREED AFTER IT UNDER THE SAME RULE AND EACH IN ITS OWN `try`, so a
  // session that cannot be freed does not leak a stepper beside it.
  for (const entry of held.clif.values()) {
    try {
      entry.session.free()
    } catch {
      /* As above. */
    }
  }
  held.clif.clear()
  for (const entry of held.asm.values()) {
    try {
      entry.session.free()
      // Only return Blink modules whose stepper disposed cleanly.
      blinkPool.release(entry.blink)
    } catch {
      /* As above. */
    }
  }
  held.asm.clear()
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
  epoch: epochOf,
  owns: (gen) => live?.gen === gen,
  post: (reply) => ctx.postMessage(reply),
  yieldToEventLoop,
  memory: () => wasm?.memory.buffer.byteLength ?? 0,
  result: (gen) => {
    if (live?.gen === gen) postResult(gen, live)
  },
  failed: (key, gen, thrown) => {
    const leg = legOfKey(key)
    if (leg === 'clif') clifThrew(gen, key, thrown)
    else if (leg === 'asm') asmThrew(gen, key, thrown)
    else fail(gen, thrown)
  },
})

/** What `claimLive` touches on this thread: the module, the occupant, and the parts the last generation kept. */
const claim: Claim = {
  ready,
  dropLive,
  resetBooks: () => {
    epoch.clear()
    streams.reset()
  },
  forgetResult: () => {
    for (const key of Object.keys(heldParts)) delete heldParts[key]
    posted = null
    asmSent.clear()
  },
}

/**
 * The λ leg's pieces for the stream engine; the functions below make each other leg's under its key. The λ leg's
 * recording is what decides its value, where TM's and rxm's replay a run the session finished as it built the leg,
 * whose recording costs history alone.
 */
const LAMBDA_RECORD: RecordLeg<'lambda', Session> = {
  key: LAMBDA_KEY,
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
}

function rxmRecord(key: LegKey): RecordLeg<'rxm', Session> {
  return {
    key,
    leg: 'rxm',
    handle: (gen) => liveHandle(live, gen),
    available: (s) => s.rxmStatusFor(key).available,
    frame: (s) => s.rxmStateFor(key, RXM_WINDOW),
    bytes: LEG_FRAME_BYTES.rxm,
    step: (s) => s.stepRxmFor(key),
    end: (s) => rxmRecordEnd(s.rxmStatusFor(key)),
    raise: (s) => s.raiseRxmCapFor(key, EXTEND_STEPS),
    rewind: (s) => s.rewindRxmFor(key),
  }
}

function tmRecord(key: LegKey): RecordLeg<'tm', Session> {
  return {
    key,
    leg: 'tm',
    handle: (gen) => liveHandle(live, gen),
    available: (s) => s.tmStatusFor(key).available,
    frame: (s) => s.tmStateFor(key, TM_RADIUS),
    bytes: LEG_FRAME_BYTES.tm,
    step: (s) => s.stepTmFor(key),
    end: (s) => endOf(s.tmStatusFor(key).run),
    raise: (s) => s.raiseTmCapFor(key, EXTEND_STEPS, EXTEND_CELLS),
    rewind: (s) => s.rewindTmFor(key),
  }
}

/**
 * A STEPPER IS BUILT ONLY FROM A PROGRAM THE CLIF LEG CAN RUN, so a built one is available. Its cap counts
 * `EXTEND_STEPS` loop ticks rather than instructions, as the compiled program's own step cap does.
 */
function clifRecord(key: LegKey): RecordLeg<'clif', ClifHandle> {
  return {
    key,
    leg: 'clif',
    handle: (gen) => (live?.gen === gen ? (live.clif.get(key)?.session ?? null) : null),
    available: () => true,
    frame: (s) => s.state(CLIF_WINDOW),
    endFrame: (s) => s.state(CLIF_WINDOW),
    bytes: LEG_FRAME_BYTES.clif,
    step: (s) => s.step(),
    end: (s) => rxmRecordEnd(s.status()),
    raise: (s) => s.raiseCap(EXTEND_STEPS),
    rewind: (s) => s.rewind(),
  }
}

function asmRecord(key: LegKey): RecordLeg<'asm', AsmHandle> {
  return {
    key,
    leg: 'asm',
    handle: (gen) => (live?.gen === gen ? (live.asm.get(key)?.session ?? null) : null),
    available: () => true,
    frame: (s) => s.state(),
    bytes: LEG_FRAME_BYTES.asm,
    step: (s) => s.step(),
    end: (s) => s.end(),
    raise: (s) => s.raise(),
    rewind: (s) => s.rewind(),
  }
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

/** `key`'s machine with its tapes' names: its own for a symbolic one, whose registers each have a tape. */
function tmCompiled(session: Session, key: LegKey): TmCompiled {
  const program = session.tmProgramFor(key)
  return { program, tapeNames: program.symbolic?.map((tape) => tape.name) ?? (tapeNames() as string[]) }
}

function tmLeg(session: Session, key: LegKey): TmLeg {
  const status = session.tmStatusFor(key)
  if (!status.available) return { status, value: null }
  return { status, value: session.tmValueFor(key) }
}

function rxmLeg(session: Session, key: LegKey): RxmLeg {
  const status = session.rxmStatusFor(key)
  if (!status.available) return { status, value: null }
  return { status, value: session.rxmValueFor(key) }
}

/**
 * Hold `key`'s part in `heldParts`, read as `postResult` reads it, unless the generation has posted a `result`, or a
 * part is held already and the leg is still in the fill that followed it. **CALLED BEFORE ITS STREAM IS DROPPED OR
 * REPLACED**, which says whether that fill has ended.
 */
function holdPart(key: LegKey, held: Live): void {
  if (posted !== null || (key in heldParts && streams.filling()[key] === true)) return
  const leg = legOfKey(key)
  switch (leg) {
    case 'lambda':
      heldParts[key] = lambdaLeg(held.session)
      break
    case 'rxm':
      heldParts[key] = rxmLeg(held.session, key)
      break
    case 'tm':
      heldParts[key] = tmLeg(held.session, key)
      break
    // NOTHING TO HOLD: neither has a stream before the generation's `result`, which its build waits for (`runResult`).
    case 'clif':
    case 'asm':
      return
  }
}

/**
 * Post the live session's `result`, through `keepInFlight` so that a leg being recorded again is not read mid-fill,
 * and `keepDecided` so that a value decided before a rewind is not taken away by the rewound cursor's
 * `Unfinished`, and keep what it posted as `posted`. The stream engine posts here (`StreamHost.result`), after a
 * build's, an ensured leg's or a CLIF pass's first fills and at a leg's end, `pinned` while a TM leg held has a width
 * its flags pinned, and `curried` as the session was lowered.
 */
function postResult(gen: number, held: Live): void {
  const read: Record<LegKey, LambdaLeg | RxmLeg | TmLeg> = {
    [LAMBDA_KEY]: lambdaLeg(held.session),
  }
  for (const key of held.rxmKeys) read[key] = rxmLeg(held.session, key)
  for (const key of held.tmKeys) read[key] = tmLeg(held.session, key)
  // A STEPPER THAT THROWS AS IT IS READ COSTS THE `result` ITS STEPPER PART ALONE: the other legs ran.
  for (const key of held.clifAbsent) read[key] = CLIF_ABSENT
  for (const [key, entry] of held.clif) {
    read[key] = clifRead(gen, key, () => clifPart(entry.session.status(), entry.session.value())) ?? CLIF_ABSENT
  }
  for (const key of held.asmAbsent) read[key] = ASM_ABSENT
  for (const [key, entry] of held.asm) {
    read[key] = asmRead(gen, key, () => entry.session.part()) ?? ASM_ABSENT
  }
  const rawFilling = streams.filling()
  const filling: Record<LegKey, boolean> = {}
  for (const key of Object.keys(read)) filling[key] = rawFilling[key] === true
  posted = keepDecided(posted, keepInFlight(posted ?? heldParts, read, filling))
  asmSent.clear()
  for (const [key, part] of Object.entries(posted)) {
    if (legOfKey(key) === 'asm' && part.status.available) asmSent.add(key)
  }
  held.hadExecAsm = false
  ctx.postMessage({
    kind: 'result',
    gen,
    legs: posted,
    pinned: held.pinnedTmKeys.size > 0,
    curried: held.session.loweredCurried(),
  })
}

async function onCompile(req: Extract<RunRequest, { kind: 'compile' }>): Promise<void> {
  const result = resultToCome(req.gen)
  runResult = result
  await claimLive(claim)

  const { diagnostics, session } = compileSession(
    req.src,
    req.language ?? 'redextape',
    req.currying ?? 'curried',
  ) as CompileResult
  if (session === null) {
    ctx.postMessage({ kind: 'no-session', gen: req.gen, diagnostics })
    return
  }
  // Deliberate silence: a newer `compile` request landed while this one waited on `claimLive`. This
  // session was never posted anywhere, so freeing it and returning is the whole cleanup.
  if (latest !== req.gen) {
    session.free()
    return
  }

  const held: Live = {
    gen: req.gen,
    session,
    pinnedTmKeys: new Set(),
    rxmKeys: new Set(),
    tmKeys: new Set(),
    clif: new Map(),
    asm: new Map(),
    asmConfigs: new Map(),
    clifAbsent: new Set(),
    asmAbsent: new Set(),
    rxmRefs: new Map(),
    consumerRxm: new Map(),
    legTokens: new Map(),
    hadExecAsm: false,
  }
  live = held

  const lambda = session.lambdaStatus()
  const statuses: Record<LegKey, LegStatus[Leg]> = { [LAMBDA_KEY]: lambda }
  const programs: Record<LegKey, LegProgram[keyof LegProgram] | null> = {}
  const capped: Record<LegKey, boolean> = { [LAMBDA_KEY]: false }
  const recordLegs: RecordLeg[] = [LAMBDA_RECORD]
  const clifJobs: { key: LegKey; rxmKey: LegKey; listing: Listing; token: number }[] = []
  const asmJobs: { key: LegKey; rxmKey: LegKey; config: AsmConfig; token: number }[] = []
  const seenKeys = new Set<LegKey>([LAMBDA_KEY])

  epoch.set(LAMBDA_KEY, 0)
  held.legTokens.set(LAMBDA_KEY, ++nextLegToken)

  // `ensureTm` RUNS THE WHOLE TM LEG and is one uninterruptible call, as `ensureRxmFor` runs the rxm one. Off the main
  // thread that can only delay the next result; it can never block input, highlighting or linting.
  for (const want of req.legs) {
    const parsed = parseFlags(want.view, want.flags) as ParsedViewFlags
    if (!parsed.ok) {
      // Delegate to Rust so invalid flags throw the canonical formatted wording into `worker-error`.
      if (want.view === 'tm') session.ensureTm(want.flags)
      else session.ensureRxmFor(want.view, want.flags)
      throw new Error(formatParsedError(parsed))
    }
    if (seenKeys.has(parsed.key)) continue
    seenKeys.add(parsed.key)

    const token = ++nextLegToken
    epoch.set(parsed.key, 0)
    held.legTokens.set(parsed.key, token)

    switch (want.view) {
      case 'rxm': {
        const rxmKey = session.ensureRxmFor('rxm', want.flags)
        held.rxmKeys.add(rxmKey)
        acquireRxmRef(held, rxmKey, rxmKey)
        const st = session.rxmStatusFor(rxmKey)
        statuses[rxmKey] = st
        // GUARDED FOR THE TM LEG'S REASON BELOW: both throw `RxmAbsent` for a program that does not lower.
        programs[rxmKey] = st.available ? { program: session.rxmProgramFor(rxmKey) } : null
        capped[rxmKey] = st.available && session.rxmCompileCappedFor(rxmKey)
        recordLegs.push(rxmRecord(rxmKey))
        break
      }
      case 'tm': {
        const tmKey = session.ensureTm(want.flags)
        held.tmKeys.add(tmKey)
        if (parsed.field_width !== null) held.pinnedTmKeys.add(tmKey)
        const st = session.tmStatusFor(tmKey)
        statuses[tmKey] = st
        // GUARDED: `tmProgramFor` and `tmCompileCappedFor` throw `TmAbsent` for a declined leg, and a throw lands in
        // the listener's `catch`, which drops the whole session.
        programs[tmKey] = st.available ? tmCompiled(session, tmKey) : null
        capped[tmKey] = st.available && session.tmCompileCappedFor(tmKey)
        recordLegs.push(tmRecord(tmKey))
        break
      }
      case 'clif': {
        const rxmKey = session.ensureRxmFor('clif', want.flags)
        acquireRxmRef(held, rxmKey, parsed.key)
        const listing: Listing = parsed.cranelift === 'speed' ? 'optimized' : 'as-built'
        held.clifAbsent.add(parsed.key)
        statuses[parsed.key] = clifCompileStatus(session.rxmStatusFor(rxmKey), listing)
        // A COMPILE BUILDS NO CLIF LISTING: a CLIF view is handed one once its stepper is built.
        programs[parsed.key] = null
        capped[parsed.key] = false
        clifJobs.push({ key: parsed.key, rxmKey, listing, token })
        break
      }
      case 'asm': {
        const rxmKey = session.ensureRxmFor('asm', want.flags)
        acquireRxmRef(held, rxmKey, parsed.key)
        const config = asmConfigOf(parsed, want)
        held.asmConfigs.set(parsed.key, config)
        held.asmAbsent.add(parsed.key)
        statuses[parsed.key] = asmCompileStatus(session.rxmStatusFor(rxmKey), config)
        programs[parsed.key] = null
        capped[parsed.key] = false
        asmJobs.push({ key: parsed.key, rxmKey, config, token })
        break
      }
    }
  }

  const rawIndex = session.baseLinkIndex(LAMBDA_BYTE_BUDGET)
  const rxmOwners: Record<LegKey, Int32Array> = {}
  for (const rxmKey of held.rxmRefs.keys()) {
    rxmOwners[rxmKey] = session.rxmOwnerFor(rxmKey)
  }
  const tmOwners: Record<LegKey, Int32Array> = {}
  for (const tmKey of held.tmKeys) {
    tmOwners[tmKey] = session.tmOwnerFor(tmKey)
  }
  const index: LinkIndexWire = {
    lambdaText: rawIndex.lambdaText,
    lambdaCut: rawIndex.lambdaCut,
    lambdaSpanStart: rawIndex.lambdaSpanStart,
    lambdaSpanEnd: rawIndex.lambdaSpanEnd,
    lambdaSpanClass: rawIndex.lambdaSpanClass,
    lambdaNodeStart: rawIndex.lambdaNodeStart,
    lambdaNodeEnd: rawIndex.lambdaNodeEnd,
    lambdaNodeId: rawIndex.lambdaNodeId,
    sourceNodeStart: rawIndex.sourceNodeStart,
    sourceNodeEnd: rawIndex.sourceNodeEnd,
    sourceNodeId: rawIndex.sourceNodeId,
    tmOwners,
    rxmOwners,
  }
  // Guarded because `lambdaTree` throws for a declined λ leg, which would drop the whole session.
  const lambdaTree = lambda.available ? session.lambdaTree(0, LAMBDA_TREE_NODES) : null

  // Record eager legs in `EAGER_LEGS` order (λ decides its value first; rxm is cheaper than TM, which can fill the
  // whole `HISTORY_BYTES` window); `compiled` goes out with every leg's step 0 before any chunk records.
  await streams.build(req.gen, recordLegs, (first) => {
    const firstOut: Record<LegKey, LegFrame[Leg] | null> = { ...first }
    for (const job of clifJobs) firstOut[job.key] = null
    for (const job of asmJobs) firstOut[job.key] = null
    ctx.postMessage(
      {
        kind: 'compiled',
        gen: req.gen,
        statuses,
        programs,
        capped,
        declinedSpan: declinedSourceSpan(session, lambda),
        linkIndex: index,
        first: firstOut,
        lambdaTree,
      },
      // Transferred rather than cloned: link indexes are large and rebuilt per compile, so structured cloning would
      // copy every typed array on every typing pause. Buffers are dead here once posted; `lambdaText` is cloned.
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
        ...Object.values(index.tmOwners).map((a) => a.buffer),
        ...Object.values(index.rxmOwners).map((a) => a.buffer),
        ...(lambdaTree === null ? [] : treeBuffers(lambdaTree)),
      ],
    )
  })

  // Deliberate silence: superseded while recording ran. The generation that wanted this result is gone.
  if (live?.gen !== req.gen) return
  // `streams.build` posts the build's `result` before resolving, so releasing `runResult` here ensures post-result
  // CLIF/asm/LLVM jobs wait for that `result`.
  result.settle()
  // AFTER THE RESULT, NOT BESIDE THE OTHER LEGS: nothing the other legs or the result do waits on CLIF/asm.
  await Promise.all([
    ...clifJobs.map((job) => recordClif(req.gen, job.key, job.rxmKey, 0, job.listing, job.token)),
    ...asmJobs.map((job) => recordAsm(req.gen, job.key, job.rxmKey, 0, job.config, job.token)),
  ])
}

/**
 * The live session, when it is still `gen`'s and `key`'s leg still at epoch `at` under `token`; else `null`, and the
 * CLIF pass that asks has been replaced: by a newer run, which dropped this session, or by a newer request for the leg
 * or its drop.
 */
function clifOwner(gen: number, key: LegKey, at: number, token: number): Live | null {
  return live?.gen === gen && epochOf(key) === at && live.legTokens.get(key) === token ? live : null
}

/**
 * The CLIF pass: load `pkg-clif`, build a stepper of `listing` from `rxmKey`'s `clifInputFor`, post the
 * listing, and record the leg from step 0 under epoch `at`: the engine posts the `result` that carries its part as the
 * fill ends, while the leg is still this request's.
 *
 * **EVERY AWAIT IS FOLLOWED BY `clifOwner`**, since a newer run or CLIF request can be dispatched at any of them: a
 * pass that went on would build from, and record into, a generation it does not own. **A LOAD OR A BUILD THAT FAILS
 * POSTS ITS TEXT, NOT A `worker-error`**, which would drop a session whose other legs ran.
 */
async function recordClif(
  gen: number,
  key: LegKey,
  rxmKey: LegKey,
  at: number,
  listing: Listing,
  token: number,
): Promise<void> {
  if (clifOwner(gen, key, at, token) === null) return
  const clif = await loadClifAndSay()
  if (clif === null) return
  const held = clifOwner(gen, key, at, token)
  if (held === null) return
  const input = held.session.clifInputFor(rxmKey)
  if (input === null) {
    ctx.postMessage({
      kind: 'clif-listing',
      key,
      gen,
      epoch: at,
      listing: null,
      error: held.session.rxmStatusFor(rxmKey).reason,
    })
    return
  }
  let stepper: ClifHandle
  try {
    stepper = new clif.ClifSession(input, listing)
  } catch (e) {
    // `ClifSession` throws its sentence as a string, not an `Error`.
    ctx.postMessage({ kind: 'clif-listing', key, gen, epoch: at, listing: null, error: String(e) })
    return
  }
  if (clifOwner(gen, key, at, token) === null) {
    try {
      stepper.free()
    } catch {
      /* Ignore cleanup errors on superseded steppers. */
    }
    return
  }
  dropClif(key)
  held.clifAbsent.delete(key)
  held.clif.set(key, { session: stepper, listing, rxmKey })
  const rows = clifRead(gen, key, () => stepper.listing())
  if (rows === null) return
  const rxmOwner = held.session.rxmOwnerFor(rxmKey)
  ctx.postMessage({ kind: 'clif-listing', key, gen, epoch: at, listing: rows, level: listing, error: null, rxmOwner }, [
    rxmOwner.buffer,
  ])
  await clifRecorded(gen, key, () => streams.fresh(gen, clifRecord(key), at))
}

/**
 * `record`, a recording of generation `gen`'s CLIF leg under `key`, or `null` once its stepper has thrown, which
 * `clifThrew` is then told.
 */
async function clifRecorded<T>(gen: number, key: LegKey, record: () => Promise<T>): Promise<T | null> {
  try {
    return await record()
  } catch (e) {
    clifThrew(gen, key, e)
    return null
  }
}

/** `clifRecorded` for a `read` of a CLIF stepper that records nothing: its listing, or its part. */
function clifRead<T>(gen: number, key: LegKey, read: () => T): T | null {
  try {
    return read()
  } catch (e) {
    clifThrew(gen, key, e)
    return null
  }
}

/**
 * Generation `gen`'s CLIF stepper under `key` threw `thrown`. **A STEPPER THAT THROWS IS DROPPED, AND ITS CLIF VIEW
 * SAYS WHY**, as for a build that fails: left to the listener's `catch`, the throw would be a `worker-error`, which
 * drops a session whose other legs ran. **EVERY CALL ON A STEPPER BUT ITS `free` IS MADE UNDER `clifRecorded` OR
 * `clifRead`**, or in one of the engine's chunks, whose throw the engine hands to `StreamHost.failed`, so no call on
 * one reaches that `catch`. **ITS PART OF THE LAST `result` GOES WITH IT**, as when the leg is ensured again: a
 * `result` read while the leg is in its first fill keeps the leg's last part (`keepInFlight`), which would say the
 * stepper dropped here is running.
 */
function clifThrew(gen: number, key: LegKey, thrown: unknown): void {
  dropClif(key)
  live?.clifAbsent.add(key)
  streams.drop(key, { failed: true })
  if (posted !== null) posted = { ...posted, [key]: CLIF_ABSENT }
  const error = thrown instanceof Error ? thrown.message : String(thrown)
  ctx.postMessage({ kind: 'clif-listing', key, gen, epoch: epochOf(key), listing: null, error })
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

/** `clifOwner` for the asm pass. */
function asmOwner(gen: number, key: LegKey, at: number, token: number): Live | null {
  return live?.gen === gen && epochOf(key) === at && live.legTokens.get(key) === token ? live : null
}

function failAsmListing(
  gen: number,
  key: LegKey,
  at: number,
  config: AsmConfig,
  held: Live | null,
  error: string,
): void {
  held?.asmAbsent.add(key)
  ctx.postMessage({ kind: 'asm-listing', key, gen, epoch: at, listing: null, config, executable: false, error })
  if (posted !== null) posted = { ...posted, [key]: ASM_ABSENT }
  if (held !== null && live === held && (asmSent.has(key) || held.hadExecAsm)) postResult(gen, held)
}

/**
 * Build and record `key`'s asm leg for `config` under epoch `at`: `arm64` loads `pkg-mc-arm64` alone and emits a
 * non-executable listing; `x86-64` loads Blink + `pkg-mc-x86-64`, disposes any prior stepper before claiming a
 * Blink module, and records from step 0. `recordClif`'s two rules hold here, `asmOwner` after each await.
 */
async function recordAsm(
  gen: number,
  key: LegKey,
  rxmKey: LegKey,
  at: number,
  config: AsmConfig,
  token: number,
): Promise<void> {
  const initialHeld = asmOwner(gen, key, at, token)
  if (initialHeld === null) return
  initialHeld.asmConfigs.set(key, config)
  if (config.emitter !== 'clif') {
    failAsmListing(gen, key, at, config, initialHeld, ASM_COPY.llvmTooltip)
    return
  }
  const loaded = await loadAsmAndSay(config.target)
  if (loaded === null) return
  const held = asmOwner(gen, key, at, token)
  if (held === null) return
  const input = held.session.clifInputFor(rxmKey)
  if (input === null) {
    failAsmListing(gen, key, at, config, held, held.session.rxmStatusFor(rxmKey).reason)
    return
  }
  if (config.target === 'arm64') {
    let listing: McListing
    try {
      listing = loaded.mc.machineCode(input, config.listing)
    } catch (e) {
      failAsmListing(gen, key, at, config, held, e instanceof Error ? e.message : String(e))
      return
    }
    const rxmOwner = held.session.rxmOwnerFor(rxmKey)
    held.asmAbsent.add(key)
    ctx.postMessage(
      { kind: 'asm-listing', key, gen, epoch: at, listing, config, executable: false, error: null, rxmOwner },
      [rxmOwner.buffer],
    )
    if (posted !== null) posted = { ...posted, [key]: ASM_ABSENT }
    if (asmSent.has(key) || held.hadExecAsm) postResult(gen, held)
    return
  }
  const mc = loaded.mc as McX86Module
  if (loaded.blink === null) return
  let exec: McExecutable
  try {
    exec = mc.machineCodeExecutable(input, config.listing)
  } catch (e) {
    failAsmListing(gen, key, at, config, held, e instanceof Error ? e.message : String(e))
    return
  }
  // Free any prior stepper before claiming Blink, so that this one takes the module it gives back and loads no other.
  dropAsm(key)
  streams.drop(key)
  let blinkMod: BlinkRawModule | null = null
  let runtime: NativeRuntimeLike | null = null
  let stepper: AsmStepper
  try {
    blinkMod = await blinkPool.acquire(loaded.blink)
    if (asmOwner(gen, key, at, token) === null) {
      blinkPool.release(blinkMod)
      return
    }
    const makeRuntime = (): NativeRuntimeLike => new mc.NativeRuntime(input, exec.safe_depth)
    runtime = makeRuntime()
    stepper = await AsmStepper.create(blinkMod, exec, runtime)
    if (asmOwner(gen, key, at, token) === null) {
      try {
        stepper.dispose()
        blinkPool.release(blinkMod)
      } catch {
        /* Ignore cleanup errors on superseded steppers. */
      }
      return
    }
    held.asmAbsent.delete(key)
    held.asm.set(key, { session: new AsmSession(stepper, makeRuntime), config, rxmKey, blink: blinkMod })
  } catch (e) {
    try {
      runtime?.free?.()
    } catch {
      /* Ignore cleanup error after a failed stepper construction. */
    }
    // Only reuse modules whose bridge finished initializing; partial setup may leave poisoned C globals.
    if (blinkMod !== null && hasBlinkBridge(blinkMod)) blinkPool.release(blinkMod)
    const still = asmOwner(gen, key, at, token)
    if (still !== null) failAsmListing(gen, key, at, config, still, e instanceof Error ? e.message : String(e))
    return
  }
  const rxmOwner = held.session.rxmOwnerFor(rxmKey)
  ctx.postMessage(
    {
      kind: 'asm-listing',
      key,
      gen,
      epoch: at,
      listing: exec.listing,
      config,
      executable: true,
      error: null,
      rxmOwner,
    },
    [rxmOwner.buffer],
  )
  await asmRecorded(gen, key, () => streams.fresh(gen, asmRecord(key), at))
}

/** `clifRecorded` for the asm leg under `key`. */
async function asmRecorded<T>(gen: number, key: LegKey, record: () => Promise<T>): Promise<T | null> {
  try {
    return await record()
  } catch (e) {
    asmThrew(gen, key, e)
    return null
  }
}

/** `clifRead` for the asm leg under `key`. */
function asmRead<T>(gen: number, key: LegKey, read: () => T): T | null {
  try {
    return read()
  } catch (e) {
    asmThrew(gen, key, e)
    return null
  }
}

/** Isolate an `asm` stepper failure to its view, for `clifThrew`'s reasons, clearing only `key`'s stepper and part. */
function asmThrew(gen: number, key: LegKey, thrown: unknown): void {
  const config = live?.asm.get(key)?.config ??
    live?.asmConfigs.get(key) ?? {
      emitter: 'clif',
      target: 'x86-64',
      listing: 'as-built',
    }
  dropAsm(key)
  live?.asmAbsent.add(key)
  streams.drop(key, { failed: true })
  if (posted !== null) posted = { ...posted, [key]: ASM_ABSENT }
  const error = thrown instanceof Error ? thrown.message : String(thrown)
  ctx.postMessage({
    kind: 'asm-listing',
    key,
    gen,
    epoch: epochOf(key),
    listing: null,
    config,
    executable: false,
    error,
  })
}

/**
 * Put a leg the session kept back at step 0, the frame `leg-ready` announces, its part held and then its stream
 * dropped: `ensureRxmFor` and `ensureTm` hand an existing key back with its cursor where that stream left it.
 */
function toStart(held: Live, leg: RecordLeg<'rxm', Session> | RecordLeg<'tm', Session>): void {
  if (!leg.available(held.session)) return
  holdPart(leg.key, held)
  streams.drop(leg.key)
  leg.rewind(held.session)
}

/**
 * Build one leg over the live session, or build it again (the request's doc in `protocol.ts`).
 *
 * **THE EPOCH IS RAISED, AND THE LEG'S STREAM AND ANY CLIF OR ASM STEPPER DROPPED, AT ONCE**, so the old recording
 * posts no more frames, and a request of the new epoch finds nothing to step until `fresh` records the new one. **A
 * CLIF OR ASM BUILD WAITS FOR THE RUN'S `result`**, and `runResult` is that run's while its session is live: the next
 * `compile` replaces it and drops the session before this thread reads another request.
 */
async function onEnsureLeg(req: Extract<RunRequest, { kind: 'ensure-leg' }>): Promise<void> {
  const held = live
  if (held === null || held.gen !== req.gen) return
  const { want } = req
  const reqEpoch = req.epoch ?? 0
  const parsed = parseFlags(want.view, want.flags) as ParsedViewFlags
  if (!parsed.ok) {
    if (want.view === 'clif') {
      ctx.postMessage({
        kind: 'clif-listing',
        key: `${want.view}:invalid`,
        gen: req.gen,
        epoch: reqEpoch,
        listing: null,
        error: formatParsedError(parsed),
      })
      return
    }
    if (want.view === 'asm') {
      const config: AsmConfig = { emitter: want.emitter ?? 'clif', target: 'x86-64', listing: 'as-built' }
      ctx.postMessage({
        kind: 'asm-listing',
        key: `${want.view}:invalid`,
        gen: req.gen,
        epoch: reqEpoch,
        listing: null,
        config,
        executable: false,
        error: formatParsedError(parsed),
      })
      return
    }
    if (want.view === 'tm') held.session.ensureTm(want.flags)
    else held.session.ensureRxmFor(want.view, want.flags)
    throw new Error(formatParsedError(parsed))
  }

  const { key } = parsed
  if (epoch.has(key) && reqEpoch <= (epoch.get(key) as number)) return
  const token = ++nextLegToken
  epoch.set(key, reqEpoch)
  held.legTokens.set(key, token)

  switch (want.view) {
    case 'rxm': {
      const kept = held.rxmRefs.has(key)
      const rxmKey = held.session.ensureRxmFor('rxm', want.flags)
      held.rxmKeys.add(rxmKey)
      acquireRxmRef(held, rxmKey, rxmKey)
      const record = rxmRecord(rxmKey)
      if (kept) toStart(held, record)
      const st = held.session.rxmStatusFor(rxmKey)
      if (!st.available) {
        const owner = new Int32Array()
        ctx.postMessage(
          {
            kind: 'leg-ready',
            key: rxmKey,
            leg: 'rxm',
            gen: req.gen,
            epoch: reqEpoch,
            status: st,
            program: null,
            capped: false,
            owner,
            first: null,
          },
          [owner.buffer],
        )
        return
      }
      const program = { program: held.session.rxmProgramFor(rxmKey) }
      const capped = held.session.rxmCompileCappedFor(rxmKey)
      await streams.fresh(req.gen, record, reqEpoch, (first) => {
        const owner = held.session.rxmOwnerFor(rxmKey)
        ctx.postMessage(
          {
            kind: 'leg-ready',
            key: rxmKey,
            leg: 'rxm',
            gen: req.gen,
            epoch: reqEpoch,
            status: st,
            program,
            capped,
            owner,
            first,
          },
          [owner.buffer],
        )
      })
      return
    }
    case 'tm': {
      const kept = held.tmKeys.has(key)
      const tmKey = held.session.ensureTm(want.flags)
      held.tmKeys.add(tmKey)
      if (parsed.field_width !== null) held.pinnedTmKeys.add(tmKey)
      const record = tmRecord(tmKey)
      if (kept) toStart(held, record)
      const st = held.session.tmStatusFor(tmKey)
      if (!st.available) {
        const owner = new Int32Array()
        ctx.postMessage(
          {
            kind: 'leg-ready',
            key: tmKey,
            leg: 'tm',
            gen: req.gen,
            epoch: reqEpoch,
            status: st,
            program: null,
            capped: false,
            owner,
            first: null,
          },
          [owner.buffer],
        )
        return
      }
      const program = tmCompiled(held.session, tmKey)
      const capped = held.session.tmCompileCappedFor(tmKey)
      await streams.fresh(req.gen, record, reqEpoch, (first) => {
        const owner = held.session.tmOwnerFor(tmKey)
        ctx.postMessage(
          {
            kind: 'leg-ready',
            key: tmKey,
            leg: 'tm',
            gen: req.gen,
            epoch: reqEpoch,
            status: st,
            program,
            capped,
            owner,
            first,
          },
          [owner.buffer],
        )
      })
      return
    }
    case 'clif': {
      const rxmKey = held.session.ensureRxmFor('clif', want.flags)
      acquireRxmRef(held, rxmKey, key)
      dropClif(key)
      streams.drop(key)
      held.clifAbsent.add(key)
      // THE PART THE LAST `result` POSTED IS THE OLD STEPPER'S, and `keepDecided` would answer the new stepper's
      // unfinished fill with it: another stepper's end, and its count of steps.
      if (posted !== null) posted = { ...posted, [key]: CLIF_ABSENT }
      const listing: Listing = parsed.cranelift === 'speed' ? 'optimized' : 'as-built'
      await runResult.posted
      await recordClif(req.gen, key, rxmKey, reqEpoch, listing, token)
      return
    }
    case 'asm': {
      const rxmKey = held.session.ensureRxmFor('asm', want.flags)
      acquireRxmRef(held, rxmKey, key)
      dropAsm(key)
      streams.drop(key)
      held.asmAbsent.add(key)
      if (posted !== null) posted = { ...posted, [key]: ASM_ABSENT }
      const config = asmConfigOf(parsed, want)
      held.asmConfigs.set(key, config)
      await runResult.posted
      await recordAsm(req.gen, key, rxmKey, reqEpoch, config, token)
      return
    }
  }
}

function onDropLeg(req: Extract<RunRequest, { kind: 'drop-leg' }>): void {
  const held = live
  if (held === null || held.gen !== req.gen) return
  const { key } = req
  if (key.startsWith('llvm:')) {
    // Bump the token so an in-flight `answerLlvm` awaiting `runResult.posted` or `loadLlvmAndSay()` cancels cleanly.
    held.legTokens.set(key, ++nextLegToken)
    releaseRxmRef(held, key)
    return
  }
  const leg = legOfKey(key)
  held.legTokens.delete(key)
  epoch.delete(key)
  if (leg === 'asm' && (asmSent.delete(key) || posted?.[key]?.status.available === true)) {
    held.hadExecAsm = true
  }
  if (posted !== null && key in posted) {
    const next = { ...posted }
    delete next[key]
    posted = next
  }
  delete heldParts[key]
  switch (leg) {
    case 'rxm':
      held.rxmKeys.delete(key)
      releaseRxmRef(held, key)
      break
    case 'tm':
      held.tmKeys.delete(key)
      held.pinnedTmKeys.delete(key)
      try {
        held.session.dropTm(key)
      } catch {
        /* Cleanup errors must not break live legs. */
      }
      break
    case 'clif':
      held.clifAbsent.delete(key)
      dropClif(key)
      releaseRxmRef(held, key)
      break
    case 'asm':
      held.asmAbsent.delete(key)
      held.asmConfigs.delete(key)
      dropAsm(key)
      releaseRxmRef(held, key)
      break
    case 'lambda':
      break
  }
  // Last, since it can end the build's fill and so post its `result`, which names every key still held.
  streams.drop(key)
}

/**
 * Answer an `llvm` request from `clifInputFor` its rxm lowering, ensured here, **AFTER THE RUN'S `result`**, as a CLIF
 * pass is, so a compile never waits on it. **EVERY AWAIT IS FOLLOWED BY A CHECK THAT THE REQUEST IS STILL THE ONE TO
 * ANSWER** (`liveToken`), and one that is not gets no answer: its view is gone, the page has asked again, or it asks
 * again for the generation it compiles next.
 */
async function answerLlvm(req: Extract<RunRequest, { kind: 'llvm' }>): Promise<void> {
  const startHeld = live?.gen === req.gen ? live : null
  if (startHeld === null) return
  const parsed = parseFlags('llvm', req.flags) as ParsedViewFlags
  const consumer = `llvm:${parsed.ok ? parsed.rxm_key : req.key}`
  const token = ++nextLegToken
  startHeld.legTokens.set(consumer, token)
  const liveToken = (): Live | null =>
    live === startHeld && live.gen === req.gen && live.legTokens.get(consumer) === token ? live : null
  await runResult.posted
  if (liveToken() === null) return
  const llvm = await loadLlvmAndSay()
  if (llvm === null) return
  const held = liveToken()
  if (held === null) return
  let rxmKey: LegKey
  try {
    rxmKey = held.session.ensureRxmFor('llvm', req.flags)
  } catch (e) {
    if (liveToken() === null) return
    const error = e instanceof Error ? e.message : String(e)
    ctx.postMessage({ kind: 'llvm', key: req.key, gen: req.gen, ir: null, error, trapped: false })
    return
  }
  const actualConsumer = `llvm:${rxmKey}`
  if (liveToken() === null) return
  acquireRxmRef(held, rxmKey, actualConsumer)
  const input = held.session.clifInputFor(rxmKey)
  if (input === null) {
    const error = held.session.rxmStatusFor(rxmKey).reason
    releaseRxmRef(held, actualConsumer)
    // An eager rxm leg already reports the decline on its step bar; standalone llvm needs an explicit answer.
    if (!held.rxmKeys.has(rxmKey)) {
      ctx.postMessage({ kind: 'llvm', key: rxmKey, gen: req.gen, ir: null, error, trapped: false })
    }
    return
  }
  try {
    const ir = llvm.llvmIr(input)
    const rxmOwner = held.session.rxmOwnerFor(rxmKey)
    ctx.postMessage({ kind: 'llvm', key: rxmKey, gen: req.gen, ir, error: null, trapped: false, rxmOwner }, [
      rxmOwner.buffer,
    ])
  } catch (e) {
    releaseRxmRef(held, actualConsumer)
    // A REFUSAL IS THROWN AS ITS SENTENCE AND A TRAP AS AN `Error`, as `machineCode` throws them.
    const trapped = e instanceof Error
    const error = trapped ? e.message : String(e)
    ctx.postMessage({ kind: 'llvm', key: rxmKey, gen: req.gen, ir: null, error, trapped })
  }
}

/**
 * `call`, an engine request for `key`'s leg, **UNDER `clifRead`/`asmRead` FOR STEPPERS**: a head or `continue` can
 * raise the stepper's cap, and an unguarded throw would drop a session whose other legs ran.
 */
function onEngine(gen: number, key: LegKey, call: () => void): void {
  const leg = legOfKey(key)
  if (leg === 'clif') clifRead(gen, key, call)
  else if (leg === 'asm') asmRead(gen, key, call)
  else call()
}

/**
 * Where the page's play head is for one leg (hidden-recording spec §5.2, §5.7): what pauses and resumes the leg's
 * recording ahead of it, and what lets it play past its cap while a view shows it.
 */
function onHead(req: Extract<RunRequest, { kind: 'head' }>): void {
  const at = { step: req.step, playing: req.playing, shown: req.shown, oldest: req.oldest }
  onEngine(req.gen, req.key, () => streams.head(req.gen, req.key, req.epoch, at))
}

/**
 * `continue` (spec §5.2): a capped leg's cap raised once and the leg back to following its head. **IT POSTS NOTHING
 * ITSELF**: a leg it records on posts its frames, and a `result` at its next end.
 */
function onExtend(req: Extract<RunRequest, { kind: 'extend' }>): void {
  onEngine(req.gen, req.key, () => streams.continue(req.gen, req.key, req.epoch))
}

/** ⏭, or a link's position at `to` (spec §5.2): the leg records on to its end, its cap or `to`, paced to its head. */
function onRun(req: Extract<RunRequest, { kind: 'run' }>): void {
  onEngine(req.gen, req.key, () => streams.run(req.gen, req.key, req.epoch, req.to))
}

/** End a leg's `run` where it got to: the leg follows its head again (spec §5.1). */
function onStop(req: Extract<RunRequest, { kind: 'stop' }>): void {
  onEngine(req.gen, req.key, () => streams.stop(req.gen, req.key, req.epoch))
}

/**
 * Take one leg back to step 0 and record its first fill again, under the epoch the request carries (hidden-recording
 * spec §5.4): the `rewind` the page posts when ↺ finds the leg's step 0 dropped from its ring. The part a session's leg
 * stood at is held first (`holdPart`) while its generation has posted no `result`.
 *
 * **A STALE GENERATION, A KEY WITH NO STREAM, OR A LEG THAT DID NOT COMPILE ANSWERS NOTHING**, the questions
 * the leg's `handle` and `available` ask: a `Session`'s rewind throws for an absent leg, and a throw drops the session.
 * **NOR DOES AN EPOCH NO NEWER THAN THE LEG'S**, whose frames the page could not tell from the fill they replaced.
 *
 * **NO `result` OF ITS OWN** (spec §5.2): one posted while its fill records keeps the leg's last part, read first if
 * none was posted (`keepInFlight`), then its decided value.
 */
async function onRewind(req: Extract<RunRequest, { kind: 'rewind' }>): Promise<void> {
  const rewound = () =>
    streams.rewind(req.gen, req.key, req.epoch, () => {
      epoch.set(req.key, req.epoch)
      if (live !== null) holdPart(req.key, live)
    })
  const leg = legOfKey(req.key)
  if (leg === 'clif') await clifRecorded(req.gen, req.key, rewound)
  else if (leg === 'asm') await asmRecorded(req.gen, req.key, rewound)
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
      case 'ensure-leg':
        await onEnsureLeg(req)
        break
      case 'drop-leg':
        onDropLeg(req)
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
      case 'asm-load':
        await loadAsmAndSay(req.target)
        break
      case 'llvm-load':
        await loadLlvmAndSay()
        break
      case 'llvm':
        await answerLlvm(req)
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
