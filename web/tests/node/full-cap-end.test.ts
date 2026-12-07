import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { compileWithCaps, initSync as initPkg, type Session } from '../../../pkg/redextape_wasm.js'
import { ClifSession, initSync as initClif } from '../../../pkg-clif/redextape_clif_wasm.js'
import type { AsmState } from '../../src/asm-view'
import { LambdaTrees } from '../../src/lambda-trees'
import type { LinkWiring } from '../../src/link-wiring'
import { PaneCollection } from '../../src/panes'
import {
  CLIF_WINDOW,
  clifFrameBytes,
  type FirstFrames,
  type FramesReply,
  type Leg,
  type RecordEnd,
  type RunReply,
  RXM_WINDOW,
  rxmFrameBytes,
  rxmRecordEnd,
} from '../../src/protocol'
import { createReplies } from '../../src/replies'
import type { SessionId } from '../../src/session-client'
import { type SessionEntry, SessionRegistry } from '../../src/sessions'
import { type RecordLeg, type StreamHost, Streams } from '../../src/streams'
import type { ClifState, ClifStatus, LambdaState, RxmState, RxmStatus, TmState } from '../../src/types'
import { legState } from './leg-fixture'
import { fakeClient } from './session-fixtures'

/**
 * **A RUN A FULL STACK, HEAP OR FRAMES CAP STOPS ENDS ON A FRAME THAT CALLS NOTHING NEXT**, on the real `pkg/` and
 * `pkg-clif/`. The cap refuses an instruction before it changes anything and counts no step, so the frame read after
 * the step before still names that instruction as the one about to run, and so does a frame read after the refusal: the
 * cursor's state answers `next` at a cap on purpose (`RxmState::next`), and the page is what puts nothing next at these
 * ends. Each leg is recorded by `Streams` and each post is handed to the page's own `frames` arm, `createReplies`.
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
const SOURCE: SessionId = 'source'

beforeAll(() => {
  initPkg({ module: read('pkg/redextape_wasm_bg.wasm') })
  initClif({ module: read('pkg-clif/redextape_clif_wasm_bg.wasm') })
})

function compiled(full: (typeof FULL)[number]): Session {
  const { session } = compileWithCaps(full.program, 'unary', null, STEPS, ...full.caps) as { session: Session | null }
  if (session === null) throw new Error(`no session for ${full.program}`)
  return session
}

/** A host that keeps every `frames` post, for one generation, failing loudly on a leg that throws. */
function host(posts: FramesReply[]): StreamHost {
  return {
    epoch: { lambda: 0, rxm: 0, tm: 0, clif: 0, asm: 0 } satisfies Record<Leg, number>,
    owns: (gen) => gen === GEN,
    post: (reply: RunReply) => {
      if (reply.kind === 'frames') posts.push(reply)
    },
    yieldToEventLoop: () => new Promise<void>((resolve) => setTimeout(resolve, 0)),
    memory: () => 0,
    result: () => undefined,
    failed: (_leg, _gen, thrown) => {
      throw thrown
    },
  }
}

/** The worker's rxm leg over `s`, written out again since `session-worker.ts` runs only as a worker. */
function rxmLeg(s: Session): RecordLeg<'rxm', Session> {
  return {
    leg: 'rxm',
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
    leg: 'clif',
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

/** A session holding every leg, empty, as `main.ts` registers the source one. */
function sourceEntry(): SessionEntry {
  return {
    id: SOURCE,
    label: 'source',
    client: fakeClient(),
    legs: {
      lambda: legState<LambdaState>(false, 1_000_000),
      rxm: legState<RxmState>(true, 1_000_000),
      tm: legState<TmState>(false, 1_000_000),
      clif: legState<ClifState>(true, 1_000_000),
      asm: legState<AsmState>(false, 1_000_000),
    },
    programs: { rxm: null, tm: null, clif: null, asm: null },
  }
}

/**
 * The page's reply switch over `entry`, the `frames` arm the only one reached. Every dependency that arm does not reach
 * is a stand-in, `results` an `undefined` behind a cast, so an arm that reaches further fails here loudly.
 */
function page(entry: SessionEntry) {
  const sessions = new SessionRegistry()
  sessions.add(entry)
  return createReplies({
    setProgram: () => undefined,
    trees: new LambdaTrees(() => ({ gen: 0, awaitingRun: false, tree: () => undefined })),
    sessions,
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
    let first: FirstFrames | null = null
    const none = <K extends Leg>(leg: K): RecordLeg<K, Session> => ({ ...rxmLeg(s), leg, handle: () => null }) as never
    await new Streams(host(posts)).build(GEN, { lambda: none('lambda'), rxm: rxmLeg(s), tm: none('tm') }, (f) => {
      first = f
    })
    const zero = (first as FirstFrames | null)?.rxm ?? null
    expect(zero, 'precondition: compiled carries the step-0 frame').not.toBeNull()

    const entry = sourceEntry()
    const rxm = entry.legs.rxm
    if (rxm === undefined || zero === null) return
    rxm.hist.push(zero, rxmFrameBytes(zero))
    const replies = page(entry)
    for (const reply of posts) replies.onReply(SOURCE, reply)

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
    const entry = sourceEntry()
    const clif = entry.legs.clif
    if (clif === undefined) return
    const replies = page(entry)
    for (const reply of posts) replies.onReply(SOURCE, reply)

    expect({ done: clif.done, newest: clif.hist.newestStep }).toEqual({
      done: full.done as RecordEnd,
      newest: status.total_steps,
    })
    clif.hist.seek(clif.hist.length - 1)
    expect(clif.hist.current).toEqual({ ...before, next: null })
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
