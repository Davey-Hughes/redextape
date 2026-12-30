import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { compileWithCaps, initSync as initPkg, type Session } from '../../../pkg/redextape_wasm.js'
import { ClifSession, initSync as initClif } from '../../../pkg-clif/redextape_clif_wasm.js'
import { initSync as initLlvm, LlvmSession } from '../../../pkg-llvm/redextape_llvm_wasm.js'
import { initSync as initMc, machineCodeExecutable, NativeRuntime } from '../../../pkg-mc-x86-64/redextape_mc_wasm.js'
import type { McExecutable } from '../../bindings/McExecutable'
import { AsmStepper, type BlinkFactory, type NativeRuntimeLike } from '../../src/asm-exec'
import { AsmSession } from '../../src/asm-session'
import { type AsmState, DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import { DEFAULT_LLVM_KEY, DEFAULT_RXM_KEY, defaultAsmKey, defaultClifKey, type LegKey } from '../../src/flag-keys'
import { LambdaTrees } from '../../src/lambda-trees'
import type { LinkWiring } from '../../src/link-wiring'
import { PaneCollection } from '../../src/panes'
import {
  asmFrameBytes,
  CLIF_WINDOW,
  clifFrameBytes,
  type FramesReply,
  HISTORY_BYTES,
  type Leg,
  type LegFrame,
  LLVM_WINDOW,
  llvmFrameBytes,
  type RecordEnd,
  RXM_WINDOW,
  rxmFrameBytes,
  rxmRecordEnd,
} from '../../src/protocol'
import { createReplies } from '../../src/replies'
import { createSession, defaultLegKey, type Session as PageSession } from '../../src/sessions'
import { type RecordLeg, type StreamHost, Streams } from '../../src/streams'
import type {
  ClifState,
  ClifStatus,
  LambdaState,
  LlvmState,
  LlvmStatus,
  RxmState,
  RxmStatus,
  TmState,
} from '../../src/types'
import blinkenlibFactory from '../../vendor/blink/blinkenlib.js'
import { legState } from './leg-fixture'
import { fakeClient } from './session-fixtures'

/**
 * **A RUN A FULL STACK, HEAP OR FRAMES CAP STOPS ENDS ON A FRAME THAT CALLS NOTHING NEXT**, on the real `pkg/`,
 * `pkg-clif/`, `pkg-llvm/` and `pkg-mc-x86-64/` with the vendored Blink. The cap refuses an instruction before it
 * changes anything and counts no step, so the frame read after the step before still names that instruction as the one
 * about to run, and for rxm, clif and llvm so does a frame read after the refusal: the cursor's state answers `next` at
 * a cap on purpose (`RxmState::next`), and the page is what puts nothing next at these ends. Each leg is recorded by
 * `Streams` and each post is handed to the page's own `frames` arm, `createReplies`.
 */

const ROOT = new URL('../../../', import.meta.url)
const read = (path: string): Buffer => readFileSync(fileURLToPath(new URL(path, ROOT)))

const DIVE = 'fn dive(n) { if n == 0 { 0 } else { dive(n - 1) } }\ndive(10)'
/** The step cap the browser tier's full-cap worker runs under: far past every full cap below. */
const STEPS = 2_000
/**
 * The instruction each cap refuses, from `redextape emit --lang rxm`: DIVE's `call dive.0`, `[1, 2, 3]`'s third `cons`.
 * `steps` and `wrote` are the run's count and its last step's write; `replies.test.ts`'s rxm frames copy the stack's.
 */
const FULL = [
  { done: 'stack-full', cap: 'Stack', program: DIVE, caps: [3, null, null], pc: 12, steps: 33, wrote: 'a0' },
  { done: 'heap-full', cap: 'Heap', program: '[1, 2, 3]', caps: [null, 2, null], pc: 6, steps: 6, wrote: 'r1' },
  { done: 'memory-full', cap: 'Mem', program: DIVE, caps: [null, null, 4], pc: 12, steps: 13, wrote: 'a0' },
] as const
const GEN = 1

beforeAll(() => {
  initPkg({ module: read('pkg/redextape_wasm_bg.wasm') })
  initClif({ module: read('pkg-clif/redextape_clif_wasm_bg.wasm') })
  initLlvm({ module: read('pkg-llvm/redextape_llvm_wasm_bg.wasm') })
  initMc({ module: read('pkg-mc-x86-64/redextape_mc_wasm_bg.wasm') })
})

function compiled(full: (typeof FULL)[number]): Session {
  const { session } = compileWithCaps(full.program, 'unary', null, STEPS, ...full.caps) as { session: Session | null }
  if (session === null) throw new Error(`no session for ${full.program}`)
  return session
}

/** A host that keeps every `frames` post, for one generation, failing loudly on a leg that throws. */
function host(posts: FramesReply[]): StreamHost {
  return {
    epoch: () => 0,
    owns: (gen) => gen === GEN,
    post: (reply) => posts.push(reply),
    yieldToEventLoop: () => new Promise<void>((resolve) => setTimeout(resolve, 0)),
    memory: () => 0,
    result: () => undefined,
    failed: (_key, _gen, thrown) => {
      throw thrown
    },
  }
}

/** The worker's rxm leg over `s`, written out again since `session-worker.ts` runs only as a worker. */
function rxmLeg(s: Session): RecordLeg<'rxm', Session> {
  return {
    key: DEFAULT_RXM_KEY,
    leg: 'rxm',
    budget: HISTORY_BYTES,
    handle: (gen) => (gen === GEN ? s : null),
    available: (x) => (x.rxmStatus() as RxmStatus).available,
    frame: (x) => x.rxmState(RXM_WINDOW) as RxmState,
    bytes: rxmFrameBytes,
    step: (x) => x.stepRxm(),
    end: (x) => rxmRecordEnd(x.rxmStatus() as RxmStatus),
    raise: () => undefined,
    rewind: (x) => x.rewindRxm(),
  }
}

/** The worker's clif leg over `c`, written out again for `rxmLeg`'s reason. */
function clifLeg(c: ClifSession): RecordLeg<'clif', ClifSession> {
  return {
    key: defaultClifKey('as-built'),
    leg: 'clif',
    budget: HISTORY_BYTES,
    handle: (gen) => (gen === GEN ? c : null),
    available: () => true,
    frame: (x) => x.state(CLIF_WINDOW) as ClifState,
    endFrame: (x) => x.state(CLIF_WINDOW) as ClifState,
    bytes: clifFrameBytes,
    step: (x) => x.step(),
    end: (x) => rxmRecordEnd(x.status() as ClifStatus),
    raise: () => undefined,
    rewind: (x) => x.rewind(),
  }
}

/** The worker's llvm leg over `l`, written out again for `rxmLeg`'s reason. */
function llvmLeg(l: LlvmSession): RecordLeg<'llvm', LlvmSession> {
  return {
    key: DEFAULT_LLVM_KEY,
    leg: 'llvm',
    budget: HISTORY_BYTES,
    handle: (gen) => (gen === GEN ? l : null),
    available: () => true,
    frame: (x) => x.state(LLVM_WINDOW) as LlvmState,
    endFrame: (x) => x.state(LLVM_WINDOW) as LlvmState,
    inside: (f) => f.in_setup,
    bytes: llvmFrameBytes,
    step: (x) => x.step(),
    end: (x) => rxmRecordEnd(x.status() as LlvmStatus),
    raise: () => undefined,
    rewind: (x) => x.rewind(),
  }
}

/** The worker's asm leg over `a`, written out again for `rxmLeg`'s reason. */
function asmLeg(a: AsmSession): RecordLeg<'asm', AsmSession> {
  return {
    key: defaultAsmKey(DEFAULT_ASM_CONFIG),
    leg: 'asm',
    budget: HISTORY_BYTES,
    handle: (gen) => (gen === GEN ? a : null),
    available: () => true,
    frame: (x) => x.state(),
    bytes: asmFrameBytes,
    step: (x) => x.step(),
    end: (x) => x.end(),
    raise: (x) => x.raise(),
    rewind: (x) => x.rewind(),
  }
}

const BLINK_WASM = read('web/vendor/blink/blinkenlib.wasm')
/** The vendored Blink, loaded as `asm-session.test.ts` loads it in Node. */
const blink: BlinkFactory = async (moduleArg) => {
  const g = globalThis as { importScripts?: () => void }
  if (typeof g.importScripts !== 'function') g.importScripts = () => {}
  return blinkenlibFactory({
    noInitialRun: true,
    wasmBinary: BLINK_WASM,
    print: () => {},
    printErr: () => {},
    ...moduleArg,
  }) as ReturnType<BlinkFactory>
}

/** An asm session over `full`'s compiled program, as `asm-session.test.ts`'s `openSession` builds one. */
async function asmSession(full: (typeof FULL)[number]): Promise<AsmSession> {
  const input = compiled(full).clifInput()
  const exec = machineCodeExecutable(input, 'as-built') as McExecutable
  const makeRuntime = (): NativeRuntimeLike => new NativeRuntime(input, exec.safe_depth)
  return new AsmSession(await AsmStepper.create(blink, exec, makeRuntime()), makeRuntime)
}

/** The program's session, every leg empty, as `main.ts` builds it. */
function freshSession(): PageSession {
  return createSession(fakeClient(), {
    legs: [
      [defaultLegKey('lambda'), legState<LambdaState>(false, 1_000_000)],
      [DEFAULT_RXM_KEY, legState<RxmState>(true, 1_000_000)],
      [defaultLegKey('tm'), legState<TmState>(false, 1_000_000)],
      [defaultLegKey('clif'), legState<ClifState>(true, 1_000_000)],
      [defaultLegKey('asm'), legState<AsmState>(false, 1_000_000)],
      [DEFAULT_LLVM_KEY, legState<LlvmState>(true, 1_000_000)],
    ],
  })
}

/**
 * The page's reply switch over `entry`, the `frames` arm the only one reached. Every dependency that arm does not reach
 * is a stand-in, `results` an `undefined` behind a cast, so an arm that reaches further fails here loudly.
 */
function page(entry: PageSession) {
  return createReplies({
    setProgram: () => undefined,
    program: () => null,
    trees: new LambdaTrees({ gen: 0, awaitingRun: false, tree: () => undefined }),
    session: entry,
    results: undefined as unknown as HTMLElement,
    view: () => ({ dispatch: () => undefined }) as unknown as EditorView,
    panes: new PaneCollection(),
    links: { setIndex: () => undefined } as unknown as LinkWiring,
    draw: () => undefined,
    frame: (cb: () => void) => cb(),
  })
}

describe('an rxm run a full cap stops', () => {
  it.each(FULL)('$cap: the cursor names the refused instruction next, before the refusal and after it', (full) => {
    const s = compiled(full)
    let before = s.rxmState(RXM_WINDOW) as RxmState
    while (s.stepRxm()) before = s.rxmState(RXM_WINDOW) as RxmState
    const after = s.rxmState(RXM_WINDOW) as RxmState
    const status = s.rxmStatus() as RxmStatus
    expect({ run: status.run, cap: status.cap }, 'precondition: the cap stopped the run').toEqual({
      run: 'Capped',
      cap: full.cap,
    })
    expect([before.next, after.next, after.pc], 'the premise: the cursor names the refused instruction next').toEqual([
      full.pc,
      full.pc,
      full.pc,
    ])
  })

  it.each(FULL)('$cap: ends, through the page, on the last step with nothing next and its write kept', async (full) => {
    const s = compiled(full)
    const posts: FramesReply[] = []
    let first: Record<LegKey, LegFrame[Leg] | null> | null = null
    await new Streams(host(posts)).build(GEN, [rxmLeg(s)], (f) => {
      first = f
    })
    const zero = ((first as Record<LegKey, LegFrame[Leg] | null> | null)?.[DEFAULT_RXM_KEY] ?? null) as RxmState | null
    expect(zero, 'precondition: compiled carries the step-0 frame').not.toBeNull()

    const entry = freshSession()
    const rxm = entry.leg<'rxm'>(DEFAULT_RXM_KEY)
    if (zero === null) return
    rxm.hist.push(zero, rxmFrameBytes(zero))
    const replies = page(entry)
    for (const reply of posts) replies.onReply(reply)

    const total = (s.rxmStatus() as RxmStatus).total_steps
    expect({ done: rxm.done, newest: rxm.hist.newestStep, length: rxm.hist.length }).toEqual({
      done: full.done as RecordEnd,
      newest: total,
      length: (total ?? 0) + 1,
    })
    rxm.hist.seek(rxm.hist.length - 1)
    const end = rxm.hist.current
    const last = lastStep(s)
    expect(last.wrote, 'precondition: the last step to run wrote a register').toBe(full.wrote)
    expect(end, "the end is the last step's frame with nothing next").toEqual({ ...last, next: null })
    expect({ step: end?.step, pc: end?.pc }).toEqual({ step: full.steps, pc: full.pc })
  })
})

describe('a clif run a full cap stops', () => {
  it.each(FULL)('$cap: ends, through the page, on its newest frame with nothing next', async (full) => {
    const c = new ClifSession(compiled(full).clifInput(), 'as-built')
    let before = c.state(CLIF_WINDOW) as ClifState
    while (c.step()) before = c.state(CLIF_WINDOW) as ClifState
    const status = c.status() as ClifStatus
    expect({ run: status.run, cap: status.cap }, 'precondition: the cap stopped the run').toEqual({
      run: 'Capped',
      cap: full.cap,
    })
    expect(before.next, 'the premise: the stepper names the refused call next').toEqual(before.at)
    expect(c.state(CLIF_WINDOW), 'and the refusal changed nothing a frame shows').toEqual(before)
    c.rewind()

    const posts: FramesReply[] = []
    await new Streams(host(posts)).fresh(GEN, clifLeg(c), 0)
    const entry = freshSession()
    const clif = entry.leg<'clif'>(defaultLegKey('clif'))
    const replies = page(entry)
    for (const reply of posts) replies.onReply(reply)

    expect({ done: clif.done, newest: clif.hist.newestStep }).toEqual({
      done: full.done as RecordEnd,
      newest: status.total_steps,
    })
    clif.hist.seek(clif.hist.length - 1)
    expect(clif.hist.current).toEqual({ ...before, next: null })
  })
})

describe('an llvm run a full cap stops', () => {
  it.each(FULL)('$cap: ends, through the page, on its newest frame with nothing next', async (full) => {
    const l = new LlvmSession(compiled(full).clifInput())
    let before = l.state(LLVM_WINDOW) as LlvmState
    while (l.step()) before = l.state(LLVM_WINDOW) as LlvmState
    const status = l.status() as LlvmStatus
    expect({ run: status.run, cap: status.cap }, 'precondition: the cap stopped the run').toEqual({
      run: 'Capped',
      cap: full.cap,
    })
    expect(before.next, 'the premise: the stepper names the refused call next').toBe(before.at)
    expect(l.state(LLVM_WINDOW), 'and the refusal changed nothing a frame shows').toEqual(before)
    l.rewind()

    const posts: FramesReply[] = []
    await new Streams(host(posts)).fresh(GEN, llvmLeg(l), 0)
    const entry = freshSession()
    const llvm = entry.leg<'llvm'>(DEFAULT_LLVM_KEY)
    const replies = page(entry)
    for (const reply of posts) replies.onReply(reply)

    expect({ done: llvm.done, newest: llvm.hist.newestStep }).toEqual({
      done: full.done as RecordEnd,
      newest: status.total_steps,
    })
    llvm.hist.seek(llvm.hist.length - 1)
    expect(llvm.hist.current).toEqual({ ...before, next: null })
  })
})

/** The native runtime trips only a steps, stack or heap cap (`redextape-mc`'s `runtime.rs`), so no asm run is `Mem`. */
const ASM_FULL = FULL.filter((full) => full.cap !== 'Mem')

describe('an asm run a full cap stops', () => {
  it.each(ASM_FULL)('$cap: ends, through the page, on its last posted frame with nothing next', async (full) => {
    const a = await asmSession(full)
    try {
      const posts: FramesReply[] = []
      await new Streams(host(posts)).fresh(GEN, asmLeg(a), 0)
      const last = posts.flatMap((post) => post.frames as AsmState[]).at(-1)
      expect(a.end(), 'precondition: the cap stopped the run').toBe(full.done)
      if (last === undefined) throw new Error('Expected at least one posted asm frame')
      expect(last.next, 'the premise: the last posted frame names the refused instruction next').toBe(last.followRow)
      expect(last.next, 'and it names one').not.toBeNull()

      const entry = freshSession()
      const asm = entry.leg<'asm'>(defaultLegKey('asm'))
      const replies = page(entry)
      for (const reply of posts) replies.onReply(reply)

      expect({ done: asm.done, newest: asm.hist.newestStep }).toEqual({
        done: full.done as RecordEnd,
        newest: last.step,
      })
      asm.hist.seek(asm.hist.length - 1)
      expect(asm.hist.current).toEqual({ ...last, next: null })
    } finally {
      a.free()
    }
  })
})

/**
 * The frame `s`'s last step to run leaves, read on a rewound cursor stepped to the end: the refused instruction next.
 */
function lastStep(s: Session): RxmState {
  s.rewindRxm()
  let last = s.rxmState(RXM_WINDOW) as RxmState
  while (s.stepRxm()) last = s.rxmState(RXM_WINDOW) as RxmState
  return last
}
