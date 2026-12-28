import type { EditorView } from '@codemirror/view'
import { afterEach, beforeEach, vi } from 'vitest'
import { DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import {
  asmTargetOfKey,
  DEFAULT_RXM_KEY,
  LAMBDA_KEY,
  type LegKey,
  legOfKey,
  rxmKeyOf,
  SYMBOLIC,
  tmEncodingOfKey,
} from '../../src/flag-keys'
import { createHeadReporter, headsOf } from '../../src/head-report'
import { LambdaTrees } from '../../src/lambda-trees'
import type { LinkIndex } from '../../src/link'
import type { LinkWiring } from '../../src/link-wiring'
import { LlvmIr } from '../../src/llvm-ir'
import { PaneCollection, VIEW_LEG, type ViewKind } from '../../src/panes'
import {
  asmCompileStatus,
  CLIF_ABSENT,
  clifCompileStatus,
  type FramesReply,
  HISTORY_BYTES,
  type Leg,
  type LegWant,
  type RecordEnd,
  type RunReply,
} from '../../src/protocol'
import { type ProgramResult, programSegments, type ResultEntry, withoutGone } from '../../src/readout'
import { createReplies } from '../../src/replies'
import { isCounted } from '../../src/results'
import { SessionClient } from '../../src/session-client'
import { createSession, legControlState, PaneSlot, startRun } from '../../src/sessions'
import { LinkPositions } from '../../src/share-positions'
import { createTransport } from '../../src/transport'
import type { LlvmListing } from '../../src/types'
import { createViewLegs, SETTLE_MS, type ViewWant } from '../../src/view-legs'
import { FACT_95 } from './clif-frames'
import { clock } from './frame-clock'
import { FACT3, frameOf } from './rxm-fixtures'
import { fakePort, noRepaint } from './session-fixtures'
import { ONE_RULE_PROGRAM, tmFrame } from './tm-machines'

export const RXM = DEFAULT_RXM_KEY
export const RXM_1 = 'rxm:3f'
export const RXM_2 = 'rxm:7ff'
export const TM_UNARY = 'tm:0:unary:auto'
export const TM_BINARY = 'tm:0:binary:auto'
export const TM_SYMBOLIC = 'tm:0:symbolic:auto'
export const CLIF = 'clif:0:none'
export const CLIF_SPEED = 'clif:0:speed'
export const CLIF_2 = 'clif:7ff:speed'
export const X86 = 'asm:0:none:x86-64'
export const X86_2 = 'asm:7ff:speed:x86-64'
export const ARM64 = 'asm:0:none:arm64'

/** The line that asks for each key. */
const LINE: Readonly<Record<LegKey, string>> = {
  [LAMBDA_KEY]: '',
  [RXM]: '',
  [RXM_1]: '-O1',
  [RXM_2]: '-O2',
  [TM_UNARY]: '--encoding unary',
  [TM_BINARY]: '--encoding binary',
  [TM_SYMBOLIC]: '--encoding symbolic',
  [CLIF]: '--cranelift-opt none',
  [CLIF_SPEED]: '--cranelift-opt speed',
  [CLIF_2]: '-O2',
  [X86]: '--target x86-64',
  [X86_2]: '-O2 --target x86-64',
  [ARM64]: '--target arm64',
}
export const lineOf = (key: LegKey): string => LINE[key] as string
/** The key the worker would answer `want` under. */
const keyOf = (want: LegWant): LegKey =>
  Object.keys(LINE).find((key) => legOfKey(key) === want.view && LINE[key] === want.flags) as LegKey

export const IR = { functions: [], lines: [] } as unknown as LlvmListing
const ASM_FRAME = {
  step: 0,
  regs: {},
  stack: [],
  heap: { heap_len: 0, cells: [], box_len: 0, boxes: [], result: null },
}
/** A frame of `key`'s leg at `step`. */
const frameAt = (key: LegKey, step: number): unknown => {
  switch (legOfKey(key)) {
    case 'rxm':
      return frameOf({ step })
    case 'tm':
      return tmFrame(0, step, '_')
    case 'clif':
      return { ...FACT_95, step }
    default:
      return { ...ASM_FRAME, step }
  }
}

/** What each view asked for at the start: its leaf, its kind and its key. */
type View = readonly [id: string, kind: ViewKind, key: LegKey]

/** The width the worker gives `key`'s run: a symbolic TM has none. */
const widthOf = (key: LegKey): number | null => (tmEncodingOfKey(key) === SYMBOLIC ? null : 8)

/**
 * A page of `views` over a worker the test speaks for. In `main.ts`'s order, a reply goes to `replies.ts`, then to
 * `heard`, the runs let go leave the stored result, and the link's positions hear it. A view's buttons are
 * `transport.ts`'s. `results` are the runs the results line has of its own.
 *
 * **IT LEAVES OUT WHAT ELSE `main.ts` DOES FOR A RUN**, each of which a browser file holds:
 * - one draw for a reply, once `heard` has it too (`drawOwed`): `tm-encoding.test.ts`;
 * - seeding a view (`unseen`) and the run it starts on (`keyFor`): `asm-switch.test.ts`, `clif-switch-hold.test.ts`;
 * - taking back the ask for the IR of a view that is gone (`dropUnusedLlvm`): `llvm-recompile.test.ts`;
 * - the runs the link line goes by with no view of their kind (`answeredKeys`): `link-status-tm-closed.test.ts`.
 */
export function page(views: readonly View[], results: readonly LegKey[] = []) {
  const wants = new Map<string, ViewWant>()
  const panes = new PaneCollection()
  const parked = new Set<string>()
  const want = (id: string, kind: ViewKind, key: LegKey) => wants.set(id, { id, kind, key, flags: lineOf(key) })
  for (const key of results) want(legOfKey(key), legOfKey(key), key)
  const add = (id: string, kind: ViewKind, key: LegKey) => {
    want(id, kind, key)
    const slot = new PaneSlot(VIEW_LEG[kind], kind, key)
    // Off the page, so that a reply leaves the view to the draw's seed: all a compile calls on it is a TM view's
    // `setProgram`, to empty it.
    panes.add({ id, kind, slot, pane: { setProgram: () => undefined }, host: { isConnected: false } } as never)
  }
  for (const [id, kind, key] of views) add(id, kind, key)

  const port = fakePort()
  const client: SessionClient = new SessionClient(
    port,
    (reply) => {
      replies.onReply(reply)
      legs.heard(reply)
      forget()
      positions.onReply(reply)
    },
    noRepaint,
  )
  const session = createSession(client)
  const llvm = new LlvmIr({
    gen: () => client.gen,
    load: () => client.llvmLoad(),
    ask: (key, flags) => client.llvmIr(key, flags),
  })
  let index: LinkIndex | null = null
  const links = {
    setIndex: (next: LinkIndex | null) => {
      index = next
    },
    get index() {
      return index
    },
  } as unknown as LinkWiring
  /** As the app's draw does: each llvm view asks for the IR of the run it shows. */
  const draw = (): void => {
    for (const p of panes.of('llvm')) if (!parked.has(p.id)) llvm.want(p.slot.key, lineOf(p.slot.key))
  }
  let stored: ProgramResult | null = null
  const line = (): readonly ResultEntry[] => legs.entries((key) => isCounted(stored, key))
  /** What the app does ahead of each draw, whose readout has the entries this gives. */
  const forget = (): readonly ResultEntry[] => {
    const entries = line()
    stored = withoutGone(stored, session.legs, entries)
    return entries
  }
  /** After the views on the page changed. */
  const applied = (): void => {
    legs.reconcile()
    forget()
  }
  const onPage = () => panes.all().filter((p) => !parked.has(p.id))
  const replies = createReplies({
    session,
    results: { dataset: {} } as HTMLElement,
    view: () => ({ dispatch: () => undefined }) as unknown as EditorView,
    panes,
    links,
    trees: new LambdaTrees({ gen: 0, awaitingRun: false, tree: () => undefined }),
    draw,
    frame: (cb) => cb(),
    setProgram: (r) => {
      stored = r
    },
    program: () => stored,
    entries: (has) => legs.entries(has),
    asm: {
      loaded: () => undefined,
      wanted: () => new Set([...wants.values()].flatMap((w) => (w.kind === 'asm' && !parked.has(w.id) ? [w.key] : []))),
    },
    llvm,
  })
  const frames = clock()
  vi.stubGlobal('requestAnimationFrame', frames.frame)
  let now = 0
  const reporter = createHeadReporter({ post: (head) => client.head(head), frame: () => undefined })
  const heads = (): void => reporter.now(() => headsOf(session.legs))
  const transport = createTransport({
    session,
    draw,
    // One step for each `tick`.
    speed: () => 250,
    setSpeed: () => undefined,
    linkWiring: () => links,
    heads,
    leaving: (slot) => legs.nextOf(slot) !== slot.key,
    pressed: (slot) => legs.pressed(slot),
  })
  let moves = 0
  const legs = createViewLegs({
    session,
    wants: () => [...wants.values()].filter((w) => !parked.has(w.id)),
    shown: onPage,
    llvm,
    links: () => index,
    linkSteps: () => positions,
    play: transport.toggle,
    heads,
    moved: () => {
      moves += 1
      draw()
    },
  })
  /** Whether a view is to show `key`'s run, on the page or not. */
  const wanted = (key: LegKey): boolean => key === LAMBDA_KEY || [...wants.values()].some((w) => w.key === key)
  const positions = new LinkPositions({
    wanted,
    legs: () => session.legs,
    run: (key, to) => {
      startRun(session.leg(key), key, client, to, heads)
    },
    awaitingRun: () => client.awaitingRun,
    short: () => undefined,
    draw,
  })

  /** The keys the last compile posted carried, in order. */
  const compiledKeys = (): LegKey[] => {
    const last = port.sent.findLast((m) => m.kind === 'compile')
    return last?.kind === 'compile' ? last.legs.map(keyOf) : []
  }
  /** The request the worker builds `key`'s run for: its last `ensure-leg`, or the compile since. */
  const requestFor = (key: LegKey) =>
    port.sent.findLast((m) => m.kind === 'compile' || (m.kind === 'ensure-leg' && keyOf(m.want) === key))
  /** The epoch the worker holds `key` at: its last `ensure-leg`'s, or 0 since a compile. */
  const epochOf = (key: LegKey): number => {
    const last = requestFor(key)
    return last?.kind === 'ensure-leg' ? (last.epoch ?? 0) : 0
  }
  const statusOf = (key: LegKey, reason: string) => {
    const rxm = { available: reason === '', reason, run: null, cap: null, total_steps: null }
    if (legOfKey(key) === 'clif') return clifCompileStatus(rxm, 'as-built')
    if (legOfKey(key) === 'asm')
      return asmCompileStatus(rxm, { ...DEFAULT_ASM_CONFIG, target: asmTargetOfKey(key) ?? 'x86-64' })
    return { ...rxm, width: widthOf(key) }
  }
  const programOf = (key: LegKey): unknown =>
    legOfKey(key) === 'rxm' ? { program: FACT3 } : { program: ONE_RULE_PROGRAM, tapeNames: ['T'] }
  const isEager = (key: LegKey): boolean => legOfKey(key) === 'rxm' || legOfKey(key) === 'tm'
  let marked = 0
  const controlsOf = (id: string) => {
    const slot = p.slotOf(id)
    return legControlState(client, slot.resolve(session), slot)
  }

  const p = {
    session,
    client,
    legs,
    llvm,
    /** The budget the worker records `key` to. */
    budgetOf: (key: LegKey): number => {
      const last = requestFor(key)
      return ((last?.kind === 'compile' || last?.kind === 'ensure-leg') && last.budget) || HISTORY_BYTES
    },
    /** Whether any request posted has named a budget. */
    namedBudget: (): boolean => port.sent.some((m) => 'budget' in m),
    /** How often the page was told that a view moved. */
    moves: () => moves,
    index: () => index,
    keyOfView: (id: string): LegKey | undefined => panes.get(id)?.slot.key,
    /** Give `id`'s view the line for `key` and nothing more, as a program put in does. */
    set: (id: string, key: LegKey) => {
      want(id, wants.get(id)?.kind as ViewKind, key)
    },
    /** `set`, then tell the page, as a change of `id`'s flags does. */
    choose: (id: string, key: LegKey) => {
      const chosen = wanted(key)
      p.set(id, key)
      if (!chosen) positions.forget(key)
      applied()
    },
    /** Open a link to `steps`, its compile posted and, after `meanwhile`, answered. */
    link: (steps: Readonly<Record<LegKey, number>>, meanwhile = (): void => undefined) => {
      p.edit()
      positions.hold(client.gen, new Map(Object.entries(steps)))
      p.post()
      meanwhile()
      p.compiled()
      p.posts()
    },
    /** The steps of the link opened that a link made now passes on. */
    linkSteps: (): Readonly<Record<LegKey, number>> => Object.fromEntries(positions.pendingFor(client.gen)),
    /** A view of `kind` put on the page, on `key` from the start. */
    open: (id: string, kind: ViewKind, key: LegKey) => {
      add(id, kind, key)
      applied()
    },
    slotOf: (id: string): PaneSlot<Leg> => panes.get(id)?.slot as PaneSlot<Leg>,
    /** Press a step button of `id`'s view. */
    press: (id: string, button: '↺' | '◀' | '▶' | '⏵' | '⏭') => {
      const on = transport.events(p.slotOf(id), id)
      if (button === '↺') on.restart()
      else if (button === '◀') on.back()
      else if (button === '▶') on.forward()
      else if (button === '⏵') on.play()
      else on.toNewest()
    },
    /** Whether `⏭` is on in `id`'s view, and what its step line says. */
    toEndOn: (id: string): boolean => controlsOf(id).running,
    stepText: (id: string): string => controlsOf(id).stepText,
    /**
     * A `result` of the runs `counted`: each by its count of steps, by why it was declined, or `null` for one the worker
     * has not counted.
     */
    result: (counted: Readonly<Record<LegKey, number | string | null>>) => {
      const part = (key: LegKey, steps: number) => ({
        status: { available: true, reason: '', run: 'Ended', cap: null, total_steps: steps, width: widthOf(key) },
        value: { Value: { text: '42' } },
      })
      port.deliver({
        kind: 'result',
        gen: client.gen,
        legs: Object.fromEntries(
          Object.entries(counted).map(([key, said]) => [
            key,
            typeof said === 'number'
              ? part(key, said)
              : said === null
                ? CLIF_ABSENT
                : { status: statusOf(key, said), value: null },
          ]),
        ),
        curried: false,
      } as unknown as RunReply)
    },
    /** The runs the results line has an entry for, and its text, a segment each. */
    line,
    entries: (): string[] => {
      const entries = forget()
      return programSegments(stored, entries).map((s) => s.text)
    },
    /** One frame of the player: its first after a press takes no step, and each after that takes one. */
    tick: () => {
      now += 4
      frames.run(now)
    },
    /** Where the worker was last told `key`'s head is. */
    headTold: (key: LegKey): number | undefined => {
      const last = port.sent.findLast((m) => m.kind === 'head' && m.key === key)
      return last?.kind === 'head' ? last.step : undefined
    },
    close: (id: string) => {
      wants.delete(id)
      panes.remove(id)
      applied()
    },
    /** Make `id`'s view one of `kind`, as its title's menu does, and give the first entries the line has after it. */
    turn: (id: string, kind: ViewKind, key: LegKey): readonly ResultEntry[] => {
      panes.remove(id)
      add(id, kind, key)
      legs.reconcile()
      const first = line()
      forget()
      return first
    },
    park: (id: string, on: boolean) => {
      if (on) parked.add(id)
      else parked.delete(id)
      applied()
    },
    /** The leg requests posted since the last call, in order. */
    posts: (): string[] => {
      const since = port.sent.slice(marked)
      marked = port.sent.length
      return since.flatMap((m) => {
        if (m.kind === 'ensure-leg') return [`ensure ${keyOf(m.want)} at ${m.epoch}`]
        if (m.kind === 'drop-leg') return [`drop ${m.key}`]
        if (m.kind === 'run') return [`run ${m.key} to ${m.to ?? 'its end'}`]
        if (m.kind === 'stop') return [`stop ${m.key}`]
        return m.kind === 'llvm' ? [`ir ${m.key}`] : []
      })
    },
    /** Claim a generation, as a keystroke does. */
    edit: () => client.supersede(),
    /** Post the compile the last `edit` waits for, and say which keys it carries. */
    post: (): LegKey[] => {
      const wanted = legs.compileWants()
      client.request(client.gen, 'src', wanted.legs, undefined, undefined, wanted.budget)
      return compiledKeys()
    },
    /** The worker's `compiled` for the last post, with `refused` saying which legs it declines and why. */
    compiled: (refused: Readonly<Record<LegKey, string>> = {}) => {
      const keys = compiledKeys()
      const table = (value: (key: LegKey) => unknown) => Object.fromEntries(keys.map((k) => [k, value(k)]))
      const runs = (key: LegKey): boolean => isEager(key) && refused[key] === undefined
      port.deliver({
        kind: 'compiled',
        gen: client.gen,
        statuses: table((key) => statusOf(key, refused[key] ?? '')),
        programs: table((key) => (runs(key) ? programOf(key) : null)),
        capped: {},
        declinedSpan: null,
        linkIndex: {
          sourceNodeId: Uint32Array.of(99),
          sourceNodeStart: Uint32Array.of(0),
          sourceNodeEnd: Uint32Array.of(1),
          tmOwners: Object.fromEntries(keys.filter((k) => legOfKey(k) === 'tm').map((k) => [k, Int32Array.of(99)])),
          rxmOwners: Object.fromEntries(keys.flatMap((k) => rxmKeyOf(k) ?? []).map((k) => [k, Int32Array.of(99)])),
        },
        first: table((key) => (runs(key) ? frameAt(key, 0) : null)),
        lambdaTree: null,
      } as unknown as RunReply)
    },
    /** An edit posted and answered, with no run recorded past what the answer carries. */
    start: (refused: Readonly<Record<LegKey, string>> = {}) => {
      p.edit()
      p.post()
      p.compiled(refused)
      p.posts()
      moves = 0
    },
    /** `start`, every run then recorded whole. */
    run: () => {
      p.start()
      for (const key of compiledKeys()) p.whole(key)
    },
    /** `key`'s build and its first two steps, the run still recording. */
    recording: (key: LegKey) => {
      if (isEager(key)) p.legReady(key)
      else p.listing(key)
      p.frames(key, null, 1)
      p.frames(key, null, 2)
    },
    /** `recording`, then the wait after which a view at rest goes to the run. */
    settle: (key: LegKey) => {
      p.recording(key)
      vi.advanceTimersByTime(SETTLE_MS)
    },
    legReady: (key: LegKey, reason = '', epoch = epochOf(key)) =>
      port.deliver({
        kind: 'leg-ready',
        key,
        leg: legOfKey(key),
        gen: client.gen,
        epoch,
        status: statusOf(key, reason),
        program: reason === '' ? programOf(key) : null,
        capped: false,
        owner: Int32Array.of(99),
        first: reason === '' ? frameAt(key, 0) : null,
      } as unknown as RunReply),
    /** The listing of a clif or asm leg, or with `error` why it has none. */
    listing: (key: LegKey, error: string | null = null, epoch = epochOf(key)) => {
      const target = asmTargetOfKey(key)
      const config = { ...DEFAULT_ASM_CONFIG, target }
      port.deliver({
        kind: target === null ? 'clif-listing' : 'asm-listing',
        key,
        gen: client.gen,
        epoch,
        listing: error === null ? { functions: [], rows: [], target } : null,
        error,
        ...(target === null ? { level: 'as-built' } : { config, executable: error === null && target === 'x86-64' }),
      } as unknown as RunReply)
    },
    /** One chunk of a frame at each of `steps`, which `done` ends or not. */
    frames: (key: LegKey, done: RecordEnd | null, steps: number | readonly number[] = 1, epoch = epochOf(key)) =>
      port.deliver({
        kind: 'frames',
        key,
        leg: legOfKey(key),
        gen: client.gen,
        epoch,
        frames: [steps].flat().map((step) => frameAt(key, step)),
        done,
      } as unknown as FramesReply),
    /** Everything a leg has to say, up to the end of its run. */
    whole: (key: LegKey) => {
      if (!isEager(key)) p.listing(key)
      if (asmTargetOfKey(key) !== 'arm64') p.frames(key, 'ended')
    },
    ir: (key: LegKey) =>
      port.deliver({ kind: 'llvm', key, gen: client.gen, ir: IR, error: null, trapped: false } as RunReply),
    deliver: port.deliver,
  }
  return p
}

export type Page = ReturnType<typeof page>

/** Give each case of the file that calls this fake timers, and take back what `page` stubs after it. */
export function fakeTimers(): void {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
  })
  afterEach(() => {
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })
}
