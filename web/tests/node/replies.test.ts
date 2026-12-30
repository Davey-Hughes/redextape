import { EditorState } from '@codemirror/state'
import type { EditorView } from '@codemirror/view'
import { describe, expect, it, vi } from 'vitest'
import { type AsmCompiled, type AsmConfig, type AsmState, DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import { createDraw } from '../../src/draw'
import {
  DEFAULT_LLVM_KEY,
  DEFAULT_RXM_KEY,
  defaultAsmKey,
  defaultClifKey,
  defaultTmKey,
  LAMBDA_KEY,
  type LegKey,
} from '../../src/flag-keys'
import { createHeadReporter, type HeadOf } from '../../src/head-report'
import { LambdaTrees } from '../../src/lambda-trees'
import { LEGS } from '../../src/legs'
import { LinkIndex } from '../../src/link'
import type { LinkWiring } from '../../src/link-wiring'
import { PaneCollection } from '../../src/panes'
import { createPlayer } from '../../src/player'
import type { ClifCompiled, FramesReply, Leg, LlvmCompiled, RecordEnd, RunReply } from '../../src/protocol'
import {
  asmCompileStatus,
  clifCompileStatus,
  clifFrameBytes,
  lambdaFrameBytes,
  llvmCompileStatus,
  rxmFrameBytes,
  STEPPER_ABSENT,
  tmFrameBytes,
} from '../../src/protocol'
import { type ProgramResult, programRows } from '../../src/readout'
import { createReplies, type UnseenViews } from '../../src/replies'
import { resultMarked } from '../../src/result-mark'
import { isCounted } from '../../src/results'
import { SessionClient } from '../../src/session-client'
import type { LegState, Session } from '../../src/sessions'
import {
  createSession,
  defaultLegKey,
  isLegHeld,
  legControlState,
  PaneSlot,
  type PaneView,
  resetLegs,
  rewindLeg,
} from '../../src/sessions'
import { LinkPositions } from '../../src/share-positions'
import type {
  ClifListing,
  ClifState,
  LambdaState,
  LlvmProgram,
  LlvmState,
  RxmProgram,
  RxmState,
  RxmStatus,
  TmProgram,
  TmState,
} from '../../src/types'
import { FACT_95 } from './clif-frames'
import { clock } from './frame-clock'
import { legState } from './leg-fixture'
import { LLVM_PROGRAM, llvmFrame } from './llvm-frames'
import { FACT3, frameOf } from './rxm-fixtures'
import { fakeClient, fakePort, lambdaFrame, noRepaint } from './session-fixtures'
import { ONE_RULE_PROGRAM, tmFrame } from './tm-machines'
import { wireOf } from './tree-fixture'

/**
 * **WHAT A SESSION KEEPS FROM ITS OWN `compiled` REPLY** — the retention a TM pane created later is
 * seeded from.
 *
 * Without this retention a TM pane built after the last `compiled` reply would have no route to a
 * program until the next compile: `pane-host.ts` constructs the pane and seeds it from what the session
 * retained. The browser tier asserts the visible half (`pane-picker.test.ts`,
 * `pane-kind-switch.test.ts`: a pane created from the split menu or a title menu paints tapes and
 * δ-rows). This file asserts the half that has no DOM in it — the session holds what the panes were
 * told, whether or not any pane was there to be told.
 *
 * **THE COLLECTION IS EMPTY, AND THAT IS THE POINT RATHER THAN A SHORTCUT.** The retention has to
 * survive a reply that reached no pane — that is the only situation it exists for, since a session
 * with a TM pane already open needs nothing retained to look right. A test that registered a pane
 * could not tell "the session was written" from "the pane was pushed to".
 *
 * **THE STAND-INS DIVIDE IN THREE.** `view` and `links` are REACHED by the arm under test — the
 * `compiled` arm dispatches two CodeMirror effects and installs a link index — so they record, and their
 * calls are asserted below, together with `draw`'s: a green retention over a switch that fell through
 * somewhere else is not a green test. `results` is not reached by the `compiled` arm at all and is `undefined`
 * behind a cast, deliberately: an arm that starts touching it crashes this test loudly rather than passing over a fake
 * that quietly absorbs the call. There is no honester option in the node tier — an `EditorView` and an `HTMLElement`
 * both need a document, which is exactly why the browser tier owns everything about this retention that can be seen.
 *
 * **THE CLEARING ARMS ARE NOT HERE, AND THE REASON IS THAT SAME MISSING `#results`.** `no-session` and
 * `worker-error` clear the retention exactly as they clear every TM pane on the session, and both open by
 * writing `results.dataset.state` — `results` is the `undefined` behind a cast named above, so neither arm
 * can be entered at all in this tier. `tests/browser/pane-picker.test.ts` drives the failed
 * compile through the real app and asserts what it is for: a TM pane created after it is as empty as the
 * panes already on screen.
 */

const TM_KEY = defaultTmKey('unary', null)
const CLIF_KEY = defaultClifKey('as-built')
const ASM_KEY = defaultAsmKey(DEFAULT_ASM_CONFIG)
/** The key `freshSession` has `leg` under. */
const keyOf = (leg: Leg): LegKey => (leg === 'tm' ? TM_KEY : defaultLegKey(leg))

/** The program's session with every leg and nothing compiled yet, exactly as `main.ts` builds it. */
function freshSession(): Session {
  return createSession(fakeClient(), {
    legs: [
      [LAMBDA_KEY, legState<LambdaState>(false, 1_000_000)],
      [DEFAULT_RXM_KEY, legState<RxmState>(false, 1_000_000)],
      [TM_KEY, legState<TmState>(false, 1_000_000)],
      [CLIF_KEY, legState<ClifState>(false, 1_000_000)],
      [ASM_KEY, legState<AsmState>(false, 1_000_000)],
    ],
  })
}

const NO_RXM: RxmStatus = { available: false, reason: 'no rxm leg', run: null, cap: null, total_steps: null }

const compiled = (tmProgram: TmProgram | null, tapeNames: string[]): Extract<RunReply, { kind: 'compiled' }> => ({
  kind: 'compiled',
  gen: 1,
  statuses: {
    [LAMBDA_KEY]: { available: true, reason: '', node: null, run: null },
    [DEFAULT_RXM_KEY]: NO_RXM,
    [TM_KEY]: { available: true, reason: '', width: 8, run: null, total_steps: null },
    [CLIF_KEY]: clifCompileStatus(NO_RXM, 'as-built'),
    [ASM_KEY]: asmCompileStatus(NO_RXM, DEFAULT_ASM_CONFIG),
  },
  programs: {
    [DEFAULT_RXM_KEY]: null,
    [TM_KEY]: tmProgram === null ? null : { program: tmProgram, tapeNames },
    [CLIF_KEY]: null,
    [ASM_KEY]: null,
  },
  capped: { [LAMBDA_KEY]: false, [DEFAULT_RXM_KEY]: false, [TM_KEY]: false, [CLIF_KEY]: false, [ASM_KEY]: false },
  declinedSpan: null,
  linkIndex: null,
  first: { [LAMBDA_KEY]: null, [DEFAULT_RXM_KEY]: null, [TM_KEY]: null, [CLIF_KEY]: null, [ASM_KEY]: null },
  lambdaTree: null,
})

/** An index of one construct, node 99, with the owner columns given and no λ text a reader would look at. */
const indexOfNode99 = (tmOwners: Record<string, Int32Array>, rxmOwners: Record<string, Int32Array>): LinkIndex =>
  new LinkIndex({
    lambdaText: 'x',
    lambdaCut: null,
    lambdaSpanStart: new Uint32Array(),
    lambdaSpanEnd: new Uint32Array(),
    lambdaSpanClass: new Uint8Array(),
    lambdaNodeStart: new Uint32Array(),
    lambdaNodeEnd: new Uint32Array(),
    lambdaNodeId: new Uint32Array(),
    sourceNodeStart: Uint32Array.of(0),
    sourceNodeEnd: Uint32Array.of(1),
    sourceNodeId: Uint32Array.of(99),
    tmOwners,
    rxmOwners,
  })

/**
 * The switch under test, over `entry`, with no pane in the collection.
 *
 * `frame` IS OVERRIDABLE, AND DEFAULTS TO A STAND-IN, a callback run straight. A recording chunk that does not end the
 * recording schedules its redraw on `frame`, and `createReplies`' own default, `requestAnimationFrame`, is not
 * defined in this tier: a `frames` reply sent here without a stand-in would throw.
 */
function driver(
  entry: Session,
  opts: {
    frame?: (cb: () => void) => void
    trees?: LambdaTrees
    onDraw?: () => void
    clif?: NonNullable<Parameters<typeof createReplies>[0]['clif']>
    asm?: NonNullable<Parameters<typeof createReplies>[0]['asm']>
    llvm?: NonNullable<Parameters<typeof createReplies>[0]['llvm']>
    heads?: NonNullable<Parameters<typeof createReplies>[0]['heads']>
    entries?: NonNullable<Parameters<typeof createReplies>[0]['entries']>
    panes?: PaneCollection
    unseen?: UnseenViews
    /** The link index the page holds, for an arm that brings an owner column. */
    index?: LinkIndex
    /** For the `result` arm alone, which writes `results` and stores what `setProgram` takes. */
    results?: { readonly results: HTMLElement; readonly setProgram: (r: ProgramResult) => void }
  } = {},
) {
  const dispatched: unknown[] = []
  const indexed: unknown[] = []
  let drawn = 0
  let program: ProgramResult | null = null
  const view = { dispatch: (t: unknown) => dispatched.push(t) } as unknown as EditorView
  const links = {
    setIndex: (i: unknown) => indexed.push(i),
    index: opts.index ?? null,
  } as unknown as LinkWiring
  const replies = createReplies({
    setProgram: (r) => {
      program = r
      opts.results?.setProgram(r)
    },
    program: () => program,
    trees: opts.trees ?? new LambdaTrees({ gen: 0, awaitingRun: false, tree: () => undefined }),
    session: entry,
    results: opts.results?.results ?? (undefined as unknown as HTMLElement),
    view: () => view,
    panes: opts.panes ?? new PaneCollection(),
    links,
    draw: () => {
      drawn += 1
      opts.onDraw?.()
    },
    frame: opts.frame ?? ((cb: () => void) => cb()),
    ...(opts.unseen === undefined ? {} : { unseen: opts.unseen }),
    ...(opts.clif === undefined ? {} : { clif: opts.clif }),
    ...(opts.asm === undefined ? {} : { asm: opts.asm }),
    ...(opts.llvm === undefined ? {} : { llvm: opts.llvm }),
    ...(opts.heads === undefined ? {} : { heads: opts.heads }),
    ...(opts.entries === undefined ? {} : { entries: opts.entries }),
  })
  return { replies, dispatched, indexed, drawn: () => drawn, program: () => program }
}

/** `#results`, as far as the arms that write it read it. */
const noResults = (): HTMLElement => ({ dataset: {} }) as HTMLElement

describe('a session retains its last compiled machine', () => {
  /**
   * **A TM VIEW OFF THE PAGE LETS ITS MACHINE GO WHEN THE PROGRAM IS REPLACED.** Nothing reads it from then on, as the
   * view is seeded before it is drawn again, and a character machine is large (the shared history budget's note). The
   * view of `parked` is on a run the session does not hold, so no leg's own turn tells it.
   */
  it.each([
    ['a compile', compiled(ONE_RULE_PROGRAM, ['TAPE'])],
    ['a program that does not compile', { kind: 'no-session', gen: 1, diagnostics: [] } as RunReply],
  ])('takes the machine from each TM view off the page at %s', (_, reply) => {
    const entry = freshSession()
    const told: Record<string, unknown[]> = { shown: [], hidden: [], parked: [] }
    const panes = new PaneCollection()
    const unseen: UnseenViews = new WeakSet()
    const paneOf = (id: string) => ({ setProgram: (p: unknown) => told[id]?.push(p) }) as unknown as PaneView<TmState>
    const views = Object.keys(told).map((id) => ({ id, pane: paneOf(id) }))
    for (const { id, pane } of views) {
      const slot = new PaneSlot('tm')
      slot.setKey(id === 'parked' ? defaultTmKey('binary', null) : TM_KEY)
      panes.add({ id, kind: 'tm', slot, pane, host: { isConnected: id === 'shown' } as HTMLElement })
    }
    driver(entry, { panes, unseen, results: { results: noResults(), setProgram: () => undefined } }).replies.onReply(
      reply,
    )

    expect(told).toEqual({
      shown: [reply.kind === 'compiled' ? ONE_RULE_PROGRAM : null],
      hidden: [null],
      parked: [null],
    })
    expect(views.filter(({ pane }) => unseen.has(pane)).map(({ id }) => id)).toEqual(['hidden', 'parked'])
  })

  /**
   * THE RETENTION ITSELF. `tapeNames` is retained beside the program rather than derived from it —
   * `TmProgram` carries `tapes: 1` and no names at all, so a pane seeded from the program alone would
   * label its tapes by index while every pane seeded from a reply labelled them properly.
   */
  it('holds the program and the tape names a `compiled` reply carried', () => {
    const entry = freshSession()
    const { replies, dispatched, indexed, drawn } = driver(entry)

    expect(entry.programOf<'tm'>(TM_KEY)).toBeNull()
    replies.onReply(compiled(ONE_RULE_PROGRAM, ['TAPE', 'STACK']))

    expect(entry.programOf<'tm'>(TM_KEY)?.program).toBe(ONE_RULE_PROGRAM)
    expect(entry.programOf<'tm'>(TM_KEY)?.tapeNames).toEqual(['TAPE', 'STACK'])
    // AND THE REST OF THE ARM RAN — see this file's doc: the two reached stubs are what say so.
    expect(dispatched.length).toBe(1)
    expect(indexed).toEqual([null])
    expect(drawn()).toBe(1)
  })

  /**
   * **A COMPILE THAT PRODUCED NO MACHINE RETAINS NOTHING, AND `null` IS NOT A PLACEHOLDER HERE.** The
   * worker sends `programs.tm: null` for a program whose TM leg is declined, and the seeding in
   * `pane-host.ts` reads exactly this field, so a retention that kept the last machine instead would
   * hand a new pane the previous compile's δ-table over a `width` line with no machine behind it.
   */
  it('retains nothing when the reply carried no machine', () => {
    const entry = freshSession()
    const { replies } = driver(entry)

    replies.onReply(compiled(ONE_RULE_PROGRAM, ['TAPE']))
    expect(entry.programOf<'tm'>(TM_KEY)).not.toBeNull()

    replies.onReply(compiled(null, []))

    expect(entry.programOf<'tm'>(TM_KEY)).toBeNull()
  })

  /**
   * **THE SECOND COMPILE REPLACES THE FIRST RATHER THAN ADDING TO IT.** A recompile invalidates every
   * state id — `TmPane.setProgram`'s body says so, and it drops each pane's links for that reason — so an
   * entry still holding the previous machine would seed a newly created pane with a δ-table whose rows
   * name states the session no longer has.
   */
  it('holds the machine from the latest compile, not the first', () => {
    const entry = freshSession()
    const { replies } = driver(entry)
    const second: TmProgram = { ...ONE_RULE_PROGRAM, states: [{ name: 'pc1', accept: true, rules: [], instr: null }] }

    replies.onReply(compiled(ONE_RULE_PROGRAM, ['TAPE']))
    replies.onReply(compiled(second, ['REG']))

    expect(entry.programOf<'tm'>(TM_KEY)?.program).toBe(second)
    expect(entry.programOf<'tm'>(TM_KEY)?.tapeNames).toEqual(['REG'])
  })
})

/**
 * **A `clif-listing` WITH NO LISTING SAYS THE CLIF LEG HAS NO STEPPER**, so the page takes the leg's part out of the
 * result it stored: a stepper that throws is dropped with no `result` after it to say so.
 */
describe('a `clif-listing` reply with no listing', () => {
  /** The reply `session-worker.ts`'s `stepperThrew` posts for a stepper that threw, at the leg's epoch. */
  const THREW: RunReply = {
    kind: 'clif-listing',
    key: CLIF_KEY,
    gen: 1,
    epoch: 0,
    listing: null,
    error: 'the stepper threw',
  }

  it("takes the CLIF leg's part out of the stored result, at the leg's epoch alone, and draws", () => {
    const entry = freshSession()
    const { replies, drawn, program } = driver(entry, {
      results: { results: noResults(), setProgram: () => undefined },
    })
    const part = { part: 'the CLIF run' }
    const stored = () => {
      const r = program()
      return r?.kind === 'result' ? r.legs : r
    }

    replies.onReply({
      kind: 'clif-listing',
      key: CLIF_KEY,
      gen: 1,
      epoch: 0,
      listing: { functions: [], rows: [] },
      level: 'as-built',
      error: null,
    })
    replies.onReply({ kind: 'result', gen: 1, legs: { [TM_KEY]: 'tm', [CLIF_KEY]: part } } as never)
    expect(stored(), 'precondition: its part').toEqual({ [TM_KEY]: 'tm', [CLIF_KEY]: part })
    replies.onReply({
      kind: 'clif-listing',
      key: CLIF_KEY,
      gen: 1,
      epoch: 1,
      listing: null,
      error: 'the stepper threw',
    })
    expect(stored(), "another epoch's").toEqual({ [TM_KEY]: 'tm', [CLIF_KEY]: part })
    expect(drawn()).toBe(2)

    replies.onReply(THREW)
    expect(stored(), "none, at the leg's epoch").toEqual({ [TM_KEY]: 'tm' })
    expect(entry.leg(CLIF_KEY).status).toEqual({ available: false, reason: 'the stepper threw' })
    expect(drawn()).toBe(3)
  })

  it("ends the CLIF leg's ⏭ run and its following", () => {
    const entry = freshSession()
    const { replies } = driver(entry)
    const leg = entry.leg<'clif'>(CLIF_KEY)
    leg.running = true
    leg.hist.follow(true)
    leg.hist.push(FACT_95, 1)
    leg.hist.push(FACT_95, 1)

    replies.onReply(THREW)
    expect(leg.running, 'running').toBe(false)
    leg.hist.push(FACT_95, 1)
    expect(leg.hist.head, 'the head once a frame lands after it, the ring not following').toBe(1)
  })

  it("runs a link's next position once the CLIF leg's ⏭ run has thrown", () => {
    const entry = freshSession()
    const { replies } = driver(entry)
    const run = vi.fn()
    const positions = new LinkPositions({
      wanted: () => true,
      legs: () => entry.legs,
      run,
      awaitingRun: () => false,
      short: () => undefined,
      draw: () => undefined,
    })
    const hear = (reply: RunReply) => {
      replies.onReply(reply)
      positions.onReply(reply)
    }
    positions.hold(1, new Map([[LAMBDA_KEY, 50]]))
    hear(compiled(ONE_RULE_PROGRAM, ['TAPE']))
    // A `⏭` ON THE CLIF VIEW, RUNNING WHEN THE RUN'S FIRST `result` COMES, so the link's position waits for it.
    const clif = entry.leg<'clif'>(CLIF_KEY)
    clif.running = true
    positions.onReply({ kind: 'result', gen: 1 } as unknown as RunReply)
    expect(run.mock.calls, 'precondition: no run while the CLIF leg runs').toEqual([])

    hear(THREW)
    expect(run.mock.calls).toEqual([[LAMBDA_KEY, 50]])
  })

  it("stops the CLIF leg's play", () => {
    const entry = freshSession()
    const { replies } = driver(entry)
    const leg = entry.leg<'clif'>(CLIF_KEY)
    leg.hist.push(FACT_95, 1)
    leg.hist.push(FACT_95, 1)
    leg.playing = true

    replies.onReply(THREW)
    expect(leg.playing).toBe(false)
  })

  it('stops the player waking for the CLIF leg after its next frame', () => {
    const entry = freshSession()
    const { replies } = driver(entry)
    const leg = entry.leg<'clif'>(CLIF_KEY)
    leg.hist.push(FACT_95, 1)
    leg.hist.push(FACT_95, 1)
    const c = clock()
    const player = createPlayer({ speed: () => 1000, draw: () => undefined, frame: c.frame })
    player.toggle(leg)
    c.run(0)
    expect(c.pending, 'precondition: the player schedules a frame for a leg it plays').toBe(1)

    replies.onReply(THREW)
    c.run(16)
    expect(c.pending).toBe(0)
  })
})

/**
 * **A CLIF LEG HELD ACROSS AN EDIT CHANGES IN ONE DRAW** (`LegHold`): the last program's ring, end and listing stay as
 * they are until the new program's first chunk, which comes with the listing that came for it. The leg holds two frames
 * of `fact.rxt`'s step 95, so a ring emptied for the new chunk's one frame is told from one it was pushed onto.
 */
describe('a CLIF leg held across an edit', () => {
  /** The last program's listing, which the leg shows when the hold begins, and the new one's. */
  const LAST: ClifListing = { functions: [], rows: [] }
  const NEW: ClifListing = { functions: [], rows: [] }
  /** The listing `entry` holds as its CLIF program, told by identity: the two above are equal in value. */
  const shown = (entry: Session) => {
    const p = entry.programOf<'clif'>(CLIF_KEY)
    return p !== null && 'listing' in p ? p.listing : null
  }

  /** Generation 1's leg, held by the reset at the `compiled` of generation 2. */
  function held() {
    const entry = freshSession()
    const clif = legState<ClifState>(true, 1_000_000)
    for (let i = 0; i < 2; i++) clif.hist.push(FACT_95, clifFrameBytes(FACT_95))
    clif.done = 'ended'
    clif.gen = 1
    entry.legs.set(CLIF_KEY, clif)
    entry.programs.set(CLIF_KEY, { listing: LAST, level: 'as-built' })
    resetLegs(entry.legs, new Map(), '', new Set([CLIF_KEY]))
    return { entry, clif }
  }
  const listing = (epoch: number): RunReply => ({
    kind: 'clif-listing',
    key: CLIF_KEY,
    gen: 2,
    epoch,
    listing: NEW,
    level: 'as-built',
    error: null,
  })
  const chunk = (epoch: number, gen = 2): RunReply => ({
    kind: 'frames',
    key: 'clif:0:none',
    leg: 'clif',
    gen,
    epoch,
    frames: [FACT_95],
    done: null,
  })

  it('keeps the listing a clif-listing brings until its first chunk, then shows the two in one task', () => {
    const { entry, clif } = held()
    let drawn = 0
    const { replies } = driver(entry, { onDraw: () => (drawn += 1) })
    replies.onReply(listing(clif.epoch))
    expect(shown(entry), "the last program's listing, until the chunk").toBe(LAST)
    expect(clif.hist.length, 'its frames').toBe(2)
    expect(clif.done, 'its end').toBe('ended')
    expect(drawn, 'no draw for the listing alone').toBe(0)
    replies.onReply(chunk(clif.epoch))
    expect(shown(entry), "the new program's listing, with its chunk").toBe(NEW)
    expect(clif.hist.length, "the chunk's frame alone").toBe(1)
    expect(clif.hold).toBeUndefined()
    expect(drawn).toBe(1)
  })

  /**
   * **A HELD LEG'S FIRST CHUNK MAY END IT, WITH AN END FRAME** (`FramesReply`'s `endFrame`): the ring is emptied of the
   * recording it replaces, the chunk's frame pushed, and the end frame put in its place, so the ring holds the end
   * alone, at the chunk's step.
   */
  it('puts a first chunk’s end frame in the place of that chunk’s own frame', () => {
    const { entry, clif } = held()
    const { replies } = driver(entry)
    const end: ClifState = { ...FACT_95, next: null }
    replies.onReply(listing(clif.epoch))
    replies.onReply({ ...chunk(clif.epoch), done: 'ended', endFrame: end } as RunReply)
    expect({ length: clif.hist.length, newest: clif.hist.newestStep, done: clif.done }).toEqual({
      length: 1,
      newest: 0,
      done: 'ended',
    })
    expect(clif.hist.current).toBe(end)
    expect(clif.hold).toBeUndefined()
  })

  it('drops a first chunk no listing came for, and stays held', () => {
    const { entry, clif } = held()
    const { replies } = driver(entry)
    replies.onReply(chunk(clif.epoch))
    replies.onReply(listing(clif.epoch))
    replies.onReply(chunk(clif.epoch, 3))
    expect(shown(entry), "the last program's listing").toBe(LAST)
    expect(clif.hist.length, 'its frames, none pushed').toBe(2)
    expect(clif.done).toBe('ended')
    expect(clif.hold, 'still held').toBeDefined()
  })

  it('a reason in place of the listing ends the hold and empties the ring', () => {
    const { entry, clif } = held()
    const { replies } = driver(entry)
    replies.onReply({ kind: 'clif-listing', key: CLIF_KEY, gen: 2, epoch: clif.epoch, listing: null, error: 'threw' })
    expect({ hold: clif.hold, length: clif.hist.length, done: clif.done }).toEqual({
      hold: undefined,
      length: 0,
      done: null,
    })
  })

  it('lets go of the listing it kept at a compile and at a rewind', () => {
    for (const end of ['compiled', 'rewind'] as const) {
      const { entry, clif } = held()
      const { replies } = driver(entry)
      replies.onReply(listing(clif.epoch))
      expect(clif.hold?.landing?.compiled, `precondition: the listing is kept on the leg (${end})`).toEqual({
        listing: NEW,
        level: 'as-built',
      })
      if (end === 'compiled') replies.onReply(compiled(null, []))
      else rewindLeg(clif)
      expect(clif.hold, end).toBeUndefined()
    }
  })

  /** Its generation is the hold's own, so `⏵` on it goes on where the hold ends. */
  describe('or asked for again, with no rows', () => {
    /** The leg `view-legs.ts` makes for a view shown again: generation 2's, its ring empty, under a raised epoch. */
    function askedAgain() {
      const entry = freshSession()
      const clif = legState<ClifState>(true, 1_000_000)
      clif.gen = 2
      clif.epoch = 1
      clif.hold = { rewinding: true }
      entry.legs.set(CLIF_KEY, clif)
      return { entry, clif }
    }

    it('goes on playing past the hold', () => {
      const { entry, clif } = askedAgain()
      const { replies } = driver(entry)
      clif.playing = true
      replies.onReply(listing(clif.epoch))
      replies.onReply(chunk(clif.epoch))
      expect({ hold: clif.hold, playing: clif.playing }).toEqual({ hold: undefined, playing: true })
    })

    it('a reason in place of the listing ends the hold, with no frames to wait for', () => {
      const { entry, clif } = askedAgain()
      const { replies } = driver(entry)
      replies.onReply({ kind: 'clif-listing', key: CLIF_KEY, gen: 2, epoch: clif.epoch, listing: null, error: 'threw' })
      expect(clif.hold).toBeUndefined()
    })
  })
})

it("a `result` is stored with the reply's own word on a curried lowering", () => {
  for (const curried of [true, false]) {
    const stored: ProgramResult[] = []
    const { replies } = driver(freshSession(), {
      results: { results: { dataset: {} } as HTMLElement, setProgram: (r) => stored.push(r) },
    })
    replies.onReply({ kind: 'result', gen: 1, legs: {}, curried })
    expect(stored).toEqual([expect.objectContaining({ curried })])
  }
})

/**
 * **A VIEW'S CLOSE EMPTIES ITS LEG AT ONCE**, and an asm view's change of target gives its leg another key, while a
 * `result` the worker posted before it heard still counts the stepper's steps, under the key the leg had then. The other
 * kind's view is still there, and so are its rows.
 */
it.each([
  ['clif', CLIF_KEY, defaultClifKey('optimized'), ASM_KEY],
  ['asm', ASM_KEY, defaultAsmKey({ ...DEFAULT_ASM_CONFIG, listing: 'optimized' }), CLIF_KEY],
] as const)('a `result` gives a %s leg its part only while that leg has a listing', (_, key, before, other) => {
  const entry = freshSession()
  const stored: ProgramResult[] = []
  const { replies } = driver(entry, {
    results: { results: { dataset: {} } as HTMLElement, setProgram: (r) => stored.push(r) },
  })
  const part = {
    status: { available: true, reason: '', run: 'Ended', cap: null, total_steps: 9 },
    value: { Value: { text: '42' } },
  }
  const lambda = { status: { available: true } }
  const result = (named: string): RunReply =>
    ({ kind: 'result', gen: 1, legs: { [LAMBDA_KEY]: lambda, [other]: part, [named]: part } }) as never

  for (const listed of [key, other]) {
    entry.programs.set(listed, { listing: { functions: [], rows: [] }, level: 'as-built' })
  }
  replies.onReply(result(key))
  entry.programs.set(key, null)
  replies.onReply(result(key))
  replies.onReply(result(before))

  expect(stored.map((r) => (r.kind === 'result' ? r.legs : r.kind))).toEqual([
    { [LAMBDA_KEY]: lambda, [other]: part, [key]: part },
    { [LAMBDA_KEY]: lambda, [other]: part },
    { [LAMBDA_KEY]: lambda, [other]: part },
  ])
})

/**
 * **A `result`'S RXM COUNT IS WHERE COMPILE'S RUN STOPPED UNTIL THE RECORDING RUNS PAST IT** (`LegState.total`), so the
 * rxm steps row says `so far` only past it: below it the count is an end at a cap, the step cap or a full one.
 */
describe("a `result` reply's rxm steps row", () => {
  const declined = { available: false, reason: 'declined', run: null }
  const stepsRow = (compiled: number, total: number): string | undefined => {
    const entry = freshSession()
    const stored: ProgramResult[] = []
    const { replies } = driver(entry, {
      results: { results: { dataset: {} } as HTMLElement, setProgram: (r) => stored.push(r) },
    })
    const rxm = entry.leg<'rxm'>(DEFAULT_RXM_KEY)
    rxm.total = compiled
    const status: RxmStatus = { available: true, reason: '', run: 'Running', cap: null, total_steps: total }
    const legs = {
      [LAMBDA_KEY]: { status: { ...declined, node: null }, state: null, value: null, declinedSpan: null },
      [DEFAULT_RXM_KEY]: { status, value: 'Unfinished' },
      [TM_KEY]: { status: { ...declined, width: null, total_steps: null }, value: null },
      [CLIF_KEY]: STEPPER_ABSENT,
      [ASM_KEY]: STEPPER_ABSENT,
    }
    replies.onReply({ kind: 'result', gen: 1, legs } as never)
    const entries = [{ key: DEFAULT_RXM_KEY, flags: '' }]
    return programRows(stored.at(-1) ?? null, entries).find((r) => r.label === 'rxm steps')?.value
  }

  it('reads a count a stack, heap or frames cap stopped compile at as stopped at a cap, the recording short of it', () => {
    expect(stepsRow(1_234, 1_234)).toBe('stopped after 1,234 instructions at a cap')
  })

  it('reads the step cap compile stopped at as a cap, and a count a raised cap carried past it as so far', () => {
    expect(stepsRow(5_000_000, 5_000_000)).toBe('stopped after 5,000,000 instructions at a cap')
    expect(stepsRow(5_000_000, 5_100_000)).toBe('5,100,000 instructions so far')
  })
})

/**
 * **THE NEW PROGRAM'S STEP 0 IS ON THE PAGE IN THE ONE DRAW ITS `compiled` REPLY MAKES** (recompile-flash design): each
 * leg's step-0 frame in its ring and λ's step-0 tree in the cache, so no view draws an empty ring or flat text first.
 */
describe("a `compiled` reply's step-0 pictures", () => {
  it('are in the rings and the tree cache when the arm draws, and no tree is asked for', () => {
    const entry = freshSession()
    const asked: number[] = []
    const trees = new LambdaTrees({ gen: 1, awaitingRun: false, tree: (step: number) => asked.push(step) })
    const seen: unknown[] = []
    const { replies, drawn } = driver(entry, {
      trees,
      onDraw: () =>
        seen.push({
          lambda: entry.leg(LAMBDA_KEY).hist.current,
          rxm: entry.leg(DEFAULT_RXM_KEY).hist.length,
          tm: entry.leg(TM_KEY).hist.current,
          gens: [entry.leg(LAMBDA_KEY).gen, entry.leg(TM_KEY).gen],
          tree: trees.want(0),
          build: trees.buildOf(),
        }),
    })
    const tree = wireOf('(λx. x) (λy. y)')
    const [lambda, tm] = [lambdaFrame('(λx. x) (λy. y)'), tmFrame(0, 0, '#')]

    replies.onReply({
      ...compiled(ONE_RULE_PROGRAM, ['TAPE']),
      first: { [LAMBDA_KEY]: lambda, [DEFAULT_RXM_KEY]: null, [TM_KEY]: tm },
      lambdaTree: tree,
    })

    expect(drawn()).toBe(1)
    expect(seen).toEqual([{ lambda, rxm: 0, tm, gens: [1, 1], tree: { kind: 'tree', tree }, build: 1 }])
    expect(asked).toEqual([])
  })
})

/**
 * A hand-driven stand-in for `requestAnimationFrame`: `frame` queues a callback and `fire` runs one frame.
 *
 * A REAL `requestAnimationFrame` HANDS EACH QUEUED CALLBACK THE SAME FRAME — draining what is queued NOW, not what a
 * callback queues while this drain runs, is what a fake stands in for here.
 */
function frameQueue() {
  const pending: Array<() => void> = []
  return {
    pending,
    frame: (cb: () => void): void => {
      pending.push(cb)
    },
    fire: (): void => {
      const due = pending.splice(0, pending.length)
      for (const cb of due) cb()
    },
  }
}

/**
 * **A RECORDING CHUNK'S REDRAW IS COALESCED TO ONE PER FRAME** — the `frames` arm, over three legs. The worker's
 * stream engine (`streams.ts`) posts one chunk per `RECORD_CHUNK` steps while any leg records, far more often than a
 * display paints, so the arm pushes the chunk's frames at once and leaves only the paint for the next frame; the chunk
 * that ends the recording paints at once, since a rewound leg's recording gets no `result` reply to paint its last
 * frame.
 *
 * EVERY CASE RUNS FOR ALL THREE LEGS. The arm sizes a chunk by its leg's `LEG_FRAME_BYTES` entry, and a wrong entry is
 * wrong for that leg alone, so one leg's case says nothing of the rest.
 */
describe('a recording chunk redraws once per frame', () => {
  const FRAMES_LEGS = ['lambda', 'tm', 'rxm'] as const
  type FramesLeg = (typeof FRAMES_LEGS)[number]

  /** A `frames` reply for `leg` carrying steps `from` to `from + 1` under `epoch`, and the frames it carries. */
  const chunk = (
    leg: FramesLeg,
    from: number,
    done: RecordEnd | null,
    epoch = 0,
  ): { reply: FramesReply; frames: unknown[] } => {
    const steps = [from, from + 1]
    switch (leg) {
      case 'lambda': {
        const frames = steps.map((step) => ({ ...lambdaFrame(`t${step}`), step }))
        return { reply: { kind: 'frames', key: 'lambda', leg: 'lambda', gen: 1, epoch, frames, done }, frames }
      }
      case 'tm': {
        const frames = steps.map((step) => tmFrame(0, step, 'a'))
        return { reply: { kind: 'frames', key: 'tm:0:unary:auto', leg: 'tm', gen: 1, epoch, frames, done }, frames }
      }
      case 'rxm': {
        const frames = steps.map((step) => frameOf({ step }))
        return { reply: { kind: 'frames', key: 'rxm:0', leg: 'rxm', gen: 1, epoch, frames, done }, frames }
      }
    }
  }

  /**
   * The program's session, its `leg` leg and the switch over it, on a hand-driven frame queue; `drawn` counts from
   * zero.
   */
  const harness = (leg: FramesLeg) => {
    const q = frameQueue()
    const entry = freshSession()
    const d = driver(entry, { frame: q.frame })
    return {
      q,
      send: (r: RunReply) => d.replies.onReply(r),
      leg: () => entry.leg(keyOf(leg)) as LegState<unknown>,
      drawn: d.drawn,
    }
  }

  /**
   * THE HISTORY IS ASSERTED FIRST, BEFORE ANY COUNT. Only the paint may wait for the frame: the step bar, the
   * controls and the next chunk all read the leg straight, so every frame the burst carried must already be there.
   */
  it.each(FRAMES_LEGS)('%s: a burst of chunks draws once, on the frame, with the history already current', (leg) => {
    const h = harness(leg)
    const first = chunk(leg, 0, null)
    const last = chunk(leg, 4, null)
    h.send(first.reply)
    h.send(chunk(leg, 2, null).reply)
    h.send(last.reply)

    // THE RUN OPENS ON ITS FIRST FRAME, with the burst's last already behind it.
    const { hist } = h.leg()
    expect({ length: hist.length, current: hist.current }).toEqual({ length: 6, current: first.frames[0] })
    expect(h.drawn()).toBe(0)
    expect(h.q.pending.length).toBe(1)
    h.q.fire()
    expect(h.drawn()).toBe(1)
    hist.seek(hist.length - 1)
    expect(hist.current).toEqual(last.frames.at(-1))
  })

  it.each(FRAMES_LEGS)('%s: the chunk that ends the recording draws at once', (leg) => {
    const h = harness(leg)
    h.send(chunk(leg, 0, 'ended').reply)

    expect(h.leg().done).toBe('ended')
    expect(h.drawn()).toBe(1)
    expect(h.q.pending.length).toBe(0)
  })

  /**
   * **AN END'S OWN FRAME TAKES THE NEWEST FRAME'S PLACE, AFTER THE CHUNK'S FRAMES** (`FramesReply`'s `endFrame`),
   * whether that frame came in the same chunk or an earlier one, and adds no step: a clif trap counts none. The arm is
   * one for every leg, so the rxm leg's frames drive it here.
   */
  it.each([
    ['in the chunk that took its step', true],
    ['in a later chunk with no frames', false],
  ])('rxm: an end frame replaces the newest frame, %s', (_, inChunk) => {
    const h = harness('rxm')
    const before = chunk('rxm', 0, inChunk ? 'ended' : null)
    const end = frameOf({ step: 1, pc: 7, next: null })
    h.send({ ...before.reply, ...(inChunk ? { endFrame: end } : {}) } as FramesReply)
    if (!inChunk)
      h.send({ kind: 'frames', key: 'rxm:0', leg: 'rxm', gen: 1, epoch: 0, frames: [], done: 'ended', endFrame: end })

    const { hist } = h.leg()
    expect({ length: hist.length, newest: hist.newestStep, done: h.leg().done }).toEqual({
      length: 2,
      newest: 1,
      done: 'ended',
    })
    expect(hist.current).toBe(before.frames[0])
    hist.seek(1)
    expect(hist.current).toBe(end)
  })

  /**
   * **A CHUNK OF ANOTHER EPOCH THAN ITS LEG'S IS FROM A RECORDING A REWIND REPLACED**, posted before the worker took
   * the rewind: it pushes nothing, leaves the leg's end and draws nothing, and a chunk at the leg's epoch lands.
   */
  it.each(FRAMES_LEGS)('%s: a chunk of another epoch is dropped whole, and one of the leg’s own lands', (leg) => {
    const h = harness(leg)
    h.leg().epoch = 1
    h.send(chunk(leg, 0, null).reply)
    h.send(chunk(leg, 2, 'ended').reply)

    expect({ length: h.leg().hist.length, done: h.leg().done }).toEqual({ length: 0, done: null })
    expect({ drawn: h.drawn(), pending: h.q.pending.length }).toEqual({ drawn: 0, pending: 0 })

    const own = chunk(leg, 0, 'capped', 1)
    h.send(own.reply)
    expect({ length: h.leg().hist.length, done: h.leg().done }).toEqual({ length: 2, done: 'capped' })
    expect(h.leg().hist.current).toEqual(own.frames[0])
    expect(h.drawn()).toBe(1)
  })

  /**
   * **A LEG'S `gen` IS THE GENERATION OF THE FRAMES ITS RING HOLDS**, which `restart` reads to tell whether the
   * worker still holds their recording: set from each chunk the leg takes, and left by one it drops.
   */
  it.each(FRAMES_LEGS)('%s: a chunk of the leg’s epoch sets its gen, and one of another epoch leaves it', (leg) => {
    const h = harness(leg)
    h.leg().epoch = 1
    h.send({ ...chunk(leg, 0, null).reply, gen: 3 })
    expect(h.leg().gen).toBe(0)

    h.send({ ...chunk(leg, 0, null, 1).reply, gen: 3 })
    expect(h.leg().gen).toBe(3)
  })

  /**
   * A BROWSER'S FRAME CANNOT BE UNCALLED, so the one a burst scheduled still fires after the ending chunk has drawn,
   * and must find nothing left to draw.
   */
  it.each(FRAMES_LEGS)('%s: the frame left pending when the recording ends draws nothing', (leg) => {
    const h = harness(leg)
    h.send(chunk(leg, 0, null).reply)
    expect(h.q.pending.length).toBe(1)
    h.send(chunk(leg, 2, 'ended').reply)
    expect(h.drawn()).toBe(1)

    h.q.fire()
    expect(h.drawn()).toBe(1)
  })

  /**
   * **ONE PENDING FLAG FOR EVERY LEG.** The program's session records its three legs at once, so a flag kept per leg
   * would give each of them a frame of its own.
   */
  it("the program's λ, TM and rxm chunks landing before one frame share its one draw", () => {
    const q = frameQueue()
    const d = driver(freshSession(), { frame: q.frame })
    d.replies.onReply(chunk('lambda', 0, null).reply)
    d.replies.onReply(chunk('tm', 0, null).reply)
    d.replies.onReply(chunk('rxm', 0, null).reply)

    expect(d.drawn()).toBe(0)
    expect(q.pending.length).toBe(1)
    q.fire()
    expect(d.drawn()).toBe(1)
  })

  /** `frames`, charged by `leg`'s own function, named here rather than read off `LEG_FRAME_BYTES`. */
  const ownCharge = (leg: FramesLeg, frames: unknown[]): number[] => {
    switch (leg) {
      case 'lambda':
        return (frames as LambdaState[]).map((f) => lambdaFrameBytes(f))
      case 'tm':
        return (frames as TmState[]).map((f) => tmFrameBytes(f))
      case 'rxm':
        return (frames as RxmState[]).map((f) => rxmFrameBytes(f))
    }
  }

  /**
   * **EACH LEG'S FRAMES ARE CHARGED BY THAT LEG'S OWN FUNCTION.** The arm sizes a chunk through `LEG_FRAME_BYTES`, and
   * an entry that charges a leg's frame otherwise fills or empties the ring early with nothing on screen to say so. The
   * charge is read where the ring takes it, at its `push`, and checked against `ownCharge`, so that the table is
   * checked against something other than itself.
   */
  it('charges each leg’s frames by that leg’s own function', () => {
    for (const leg of FRAMES_LEGS) {
      const h = harness(leg)
      const { hist } = h.leg()
      const charged: number[] = []
      const push = hist.push.bind(hist)
      hist.push = (frame, bytes) => {
        charged.push(bytes)
        push(frame, bytes)
      }
      const { reply, frames } = chunk(leg, 0, 'ended')
      h.send(reply)
      expect(charged, leg).toEqual(ownCharge(leg, frames))
    }
  })
})

/**
 * **A FULL STACK, HEAP OR FRAMES CAP ENDS AN RXM, CLIF OR ASM LEG WITH NOTHING NEXT.** The cap refuses an instruction
 * before it changes anything and counts no step, so the leg's newest frame, read after the step before, still names
 * that instruction as the one about to run, and the worker posts no frame of its own for these ends. The page puts a
 * copy of the newest frame with `next` null in its place: every other field is the step's own, an rxm frame's `wrote`
 * among them. A step cap, which a continue resumes, keeps its `next`.
 */
describe('a chunk that ends a leg at a full cap', () => {
  const FULL = ['stack-full', 'heap-full', 'memory-full'] as const
  /** DIVE's last step before a stack cap of 3, as `full-cap-end.test.ts` reads it: `a0` written, pc12 about to run. */
  const RXM_LAST = frameOf({ step: 33, pc: 12, next: 12, wrote: 'a0', depth: 3 })
  const ASM_LAST: AsmState = {
    step: 7,
    func: 0,
    offset: 4,
    next: 5,
    followRow: 5,
    pc: 2,
    regs: {} as AsmState['regs'],
    flags: 0,
    changedRegs: [],
    depth: 3,
    stack: [],
    heap: { heap_len: 0, cells: [], box_len: 0, boxes: [], result: null },
    rtNote: null,
    returned: null,
    fault: null,
    error: null,
  }
  const LAST = {
    rxm: [frameOf({ step: 32, pc: 11, next: 11, wrote: 'r4', depth: 3 }), RXM_LAST],
    clif: [{ ...FACT_95, step: 94 }, FACT_95],
    asm: [{ ...ASM_LAST, step: 6 }, ASM_LAST],
  } as const
  type Ended = keyof typeof LAST
  const reply = (leg: Ended, frames: readonly unknown[], done: RecordEnd | null): RunReply =>
    ({
      kind: 'frames',
      key: leg === 'rxm' ? 'rxm:0' : leg === 'clif' ? 'clif:0:none' : 'asm:0:none:x86-64',
      leg,
      gen: 1,
      epoch: 0,
      frames: [...frames],
      done,
    }) as RunReply
  const ringOf = (entry: Session, leg: Ended): LegState<{ readonly next: unknown }> =>
    entry.leg(defaultLegKey(leg)) as LegState<{ readonly next: unknown }>

  it.each((['rxm', 'clif', 'asm'] as const).flatMap((leg) => FULL.map((done) => [leg, done] as const)))(
    '%s, %s: the newest frame is the last step with nothing next, the frame before it as it was',
    (leg, done) => {
      const entry = freshSession()
      const { replies } = driver(entry)
      const [before, last] = LAST[leg]
      replies.onReply(reply(leg, [before, last], done))

      const ring = ringOf(entry, leg)
      expect({ length: ring.hist.length, newest: ring.hist.newestStep, done: ring.done }).toEqual({
        length: 2,
        newest: 1,
        done,
      })
      ring.hist.seek(1)
      expect(ring.hist.current).toEqual({ ...last, next: null })
      ring.hist.seek(0)
      expect(ring.hist.current).toBe(before)
    },
  )

  it.each((['rxm', 'clif', 'asm'] as const).flatMap((leg) => FULL.map((done) => [leg, done] as const)))(
    '%s, %s: a chunk with no frames ends the newest frame an earlier chunk brought',
    (leg, done) => {
      const entry = freshSession()
      const { replies } = driver(entry)
      replies.onReply(reply(leg, LAST[leg], null))
      replies.onReply(reply(leg, [], done))

      const ring = ringOf(entry, leg)
      expect({ length: ring.hist.length, done: ring.done }).toEqual({ length: 2, done })
      ring.hist.seek(1)
      expect(ring.hist.current).toEqual({ ...LAST[leg][1], next: null })
    },
  )

  /**
   * The view's stops here are a run's end alone, as while it goes over a setup, and the head waits on the frame before
   * the newest for the one that the end puts in its place.
   */
  it.each([
    ['rxm', 'a full cap', 'stack-full', {}],
    ['clif', 'an end frame', 'ended', { endFrame: { ...FACT_95, next: null } }],
  ] as const)('%s: %s pays a step owed that the frames before it did not', (leg, _, done, end) => {
    const entry = freshSession()
    const { replies } = driver(entry)
    const { hist } = ringOf(entry, leg)
    const at = () => ({ head: hist.head, owed: hist.stepOwed })
    replies.onReply(reply(leg, LAST[leg].slice(0, 1), null))
    hist.awaitStep((frame) => frame.next === null)
    replies.onReply(reply(leg, LAST[leg].slice(1), null))
    expect(at(), 'precondition: still owed').toEqual({ head: 0, owed: true })
    replies.onReply({ ...reply(leg, [], done), ...end } as RunReply)
    expect(at()).toEqual({ head: 1, owed: false })
    expect(hist.current?.next).toBeNull()
  })

  it.each((['rxm', 'clif', 'asm'] as const).map((leg) => [leg, 'capped'] as const))(
    '%s, %s: the newest frame keeps its next',
    (leg, done) => {
      const entry = freshSession()
      const { replies } = driver(entry)
      const [before, last] = LAST[leg]
      replies.onReply(reply(leg, [before, last], done))

      const ring = ringOf(entry, leg)
      ring.hist.seek(1)
      expect({ done: ring.done, current: ring.hist.current }).toEqual({ done, current: last })
      expect(ring.hist.current).toBe(last)
    },
  )
})

/**
 * **`⏭`'S RUN IS THE PAGE'S FLAG, ENDED BY A REPLY ONLY AT THE LEG'S END** (hidden-recording plan call P1): a chunk
 * that ends the leg ends the run and its following, and a chunk posted before the page's `stop` does not set it again.
 */
describe("a frames reply and ⏭'s run", () => {
  const tmChunk = (from: number, done: RecordEnd | null): RunReply => ({
    kind: 'frames',
    key: 'tm:0:unary:auto',
    leg: 'tm',
    gen: 1,
    epoch: 0,
    frames: [from, from + 1].map((step) => tmFrame(0, step, 'a')),
    done,
  })
  /** The TM leg running and following, as `⏭`'s press leaves it, and the switch over it. */
  const running = () => {
    const entry = freshSession()
    const tm = entry.leg<'tm'>(TM_KEY)
    tm.running = true
    tm.hist.follow(true)
    const { replies, drawn } = driver(entry)
    /** Whether the ring still follows: a frame pushed by hand moves the head onto it only then. */
    const follows = () => {
      tm.hist.push(tmFrame(0, 99, 'a'), 1)
      return tm.hist.head === tm.hist.length - 1
    }
    return { tm, send: (r: RunReply) => replies.onReply(r), follows, drawn }
  }

  it.each(['ended', 'capped'] as const)('a frames reply with a `done` of %s ends the run and its following', (done) => {
    const { tm, send, follows } = running()
    send(tmChunk(0, null))
    expect(tm.running, 'precondition: a chunk with no end leaves it running').toBe(true)
    send(tmChunk(2, done))
    expect({ running: tm.running, follows: follows() }).toEqual({ running: false, follows: false })
  })

  /**
   * **A RUN THAT REACHES THE CAP WHILE THE LAST HEAD SAID PLAYING AND SHOWN ENDS THERE** (the engine raises a cap only
   * on a head it takes after the end), so its `capped` end must reach the line at once rather than leave it waiting.
   */
  it('a run ended at the cap leaves the leg capped and draws it at once', () => {
    const { tm, send, drawn } = running()
    send(tmChunk(0, null))
    const before = drawn()
    send(tmChunk(2, 'capped'))
    expect({ done: tm.done, running: tm.running, draws: drawn() - before }).toEqual({
      done: 'capped',
      running: false,
      draws: 1,
    })
  })

  it('a frames reply posted before the stop does not restart the run', () => {
    const { tm, send, follows } = running()
    tm.running = false
    tm.hist.follow(false)
    send(tmChunk(0, null))
    expect({ running: tm.running, follows: follows() }).toEqual({ running: false, follows: false })
  })
})

/**
 * **A CHUNK THAT MOVES A LEG'S OLDEST KEPT STEP REPORTS THE HEADS AT ONCE** (spec §5.5, call 26): the worker forgets
 * the λ checkpoints below the oldest step a head post names, and a background tab paints no frame for the draw's
 * report.
 */
describe("a frames reply that moves a leg's oldest step", () => {
  it('posts the heads with no draw, the λ head carrying its new oldest step', () => {
    const q = frameQueue()
    const entry = freshSession()
    const frameAt = (step: number): LambdaState => ({ ...lambdaFrame(`t${step}`), step })
    const lambda = legState<LambdaState>(false, 2 * lambdaFrameBytes(frameAt(0)))
    entry.legs.set(LAMBDA_KEY, lambda)
    // **FOLLOWING WITH NO RUN**, so that what reports is the oldest step alone, not the run's reply.
    lambda.hist.follow(true)
    const sent: Omit<HeadOf, 'held'>[] = []
    const reporter = createHeadReporter({ post: (h) => sent.push(h), frame: q.frame })
    const d = driver(entry, { frame: q.frame, heads: { now: reporter.now } })
    const chunk = (from: number): RunReply => ({
      kind: 'frames',
      key: 'lambda',
      leg: 'lambda',
      gen: 1,
      epoch: 0,
      frames: [frameAt(from), frameAt(from + 1)],
      done: null,
    })
    d.replies.onReply(chunk(0))
    expect(lambda.hist.oldestStep, 'precondition: the first chunk keeps step 0').toBe(0)
    expect(sent, 'a chunk that moves no oldest step reports nothing').toEqual([])
    d.replies.onReply(chunk(2))
    expect(lambda.hist.oldestStep, 'precondition: the second chunk dropped a step').toBeGreaterThan(0)
    expect(sent.filter((h) => h.leg === 'lambda')).toStrictEqual([
      { key: LAMBDA_KEY, leg: 'lambda', epoch: 0, step: 3, playing: false, shown: false, oldest: 1 },
    ])
    expect(d.drawn()).toBe(0)
  })
})

/**
 * **EVERY FRAMES REPLY OF A RUN REPORTS THE HEADS AT ONCE** (spec §5.1, §5.7): the worker paces a run to the head the
 * page last reported, and a background tab paints no frame for the draw's report.
 */
describe('a frames reply of a run', () => {
  it('posts the heads with no draw, though it moves no oldest step', () => {
    const q = frameQueue()
    const entry = freshSession()
    const frameAt = (step: number): LambdaState => ({ ...lambdaFrame(`t${step}`), step })
    const lambda = legState<LambdaState>(false, 100 * lambdaFrameBytes(frameAt(0)))
    entry.legs.set(LAMBDA_KEY, lambda)
    lambda.running = true
    lambda.hist.follow(true)
    const sent: Omit<HeadOf, 'held'>[] = []
    const reporter = createHeadReporter({ post: (h) => sent.push(h), frame: q.frame })
    const d = driver(entry, { frame: q.frame, heads: { now: reporter.now } })
    const chunk = (from: number): RunReply => ({
      kind: 'frames',
      key: 'lambda',
      leg: 'lambda',
      gen: 1,
      epoch: 0,
      frames: [frameAt(from), frameAt(from + 1)],
      done: null,
    })
    d.replies.onReply(chunk(0))
    d.replies.onReply(chunk(2))
    expect(lambda.hist.oldestStep, 'precondition: no chunk dropped a step').toBe(0)
    expect(sent.filter((h) => h.leg === 'lambda')).toStrictEqual([
      { key: LAMBDA_KEY, leg: 'lambda', epoch: 0, step: 1, playing: false, shown: false, oldest: 0 },
      { key: LAMBDA_KEY, leg: 'lambda', epoch: 0, step: 3, playing: false, shown: false, oldest: 0 },
    ])
    expect(d.drawn()).toBe(0)
  })
})

/** The program's rxm listing rides `compiled`, kept on the session for a view built after the reply. */
describe('a session retains its rxm listing', () => {
  const LISTING: RxmProgram = { listing: ['li\trr, #1', 'halt'], labels: [] }

  it('holds the listing a `compiled` reply carried, and nothing when it carried none', () => {
    const entry = freshSession()
    const { replies } = driver(entry)
    const rxm: RxmStatus = { available: true, reason: '', run: 'Running', cap: null, total_steps: 2 }
    const base = compiled(ONE_RULE_PROGRAM, ['TAPE'])
    replies.onReply({
      ...base,
      statuses: { ...base.statuses, [DEFAULT_RXM_KEY]: rxm },
      programs: { ...base.programs, [DEFAULT_RXM_KEY]: { program: LISTING } },
    })
    expect(entry.programOf<'rxm'>(DEFAULT_RXM_KEY)).toEqual({ program: LISTING })

    replies.onReply(compiled(ONE_RULE_PROGRAM, ['TAPE']))
    expect(entry.programOf<'rxm'>(DEFAULT_RXM_KEY)).toBeNull()
  })
})

/**
 * **COMPILE RUNS THE TM AND RXM MACHINES, SO ITS REPLY HOLDS THEIR RUNS' LENGTHS** and whether each stopped at a cap,
 * which the arm keeps on the two legs. λ and clif get none: clif's status carries a count here, which compile never
 * sends, to show the arm does not read it.
 */
describe('the `compiled` arm sets `total` and `totalCapped`', () => {
  it('on TM and rxm from the reply, a capped TM included, and on λ and clif null and false', () => {
    const entry = freshSession()
    const { replies } = driver(entry)
    const base = compiled(ONE_RULE_PROGRAM, ['TAPE'])

    replies.onReply({
      ...base,
      statuses: {
        ...base.statuses,
        [DEFAULT_RXM_KEY]: { available: true, reason: '', run: 'Running', cap: null, total_steps: 1_000_008 },
        [TM_KEY]: { available: true, reason: '', width: 8, run: null, total_steps: 5_000_000 },
        [CLIF_KEY]: { available: false, reason: '', run: null, cap: null, total_steps: 77 },
        [ASM_KEY]: { available: false, reason: '', run: null, cap: null, total_steps: 99 },
      },
      capped: { [LAMBDA_KEY]: false, [DEFAULT_RXM_KEY]: false, [TM_KEY]: true, [CLIF_KEY]: false, [ASM_KEY]: false },
    })

    const kept = Object.fromEntries(
      LEGS.map((leg) => {
        const s = entry.leg(keyOf(leg))
        return [leg, { total: s.total, totalCapped: s.totalCapped }]
      }),
    )
    expect(kept).toEqual({
      lambda: { total: null, totalCapped: false },
      rxm: { total: 1_000_008, totalCapped: false },
      tm: { total: 5_000_000, totalCapped: true },
      clif: { total: null, totalCapped: false },
      asm: { total: null, totalCapped: false },
      llvm: { total: null, totalCapped: false },
    })
  })
})

describe('asm replies and hold wiring', () => {
  const X86_CFG = { emitter: 'clif', target: 'x86-64', listing: 'as-built' } as const
  const ARM64_CFG = { emitter: 'clif', target: 'arm64', listing: 'as-built' } as const
  const SAMPLE_MC = { target: 'x86-64', functions: [], rows: [] } as never
  const SAMPLE_ASM_FRAME = {
    step: 0,
    func: 0,
    offset: 0,
    next: 1,
    followRow: 1,
    pc: 0,
    regs: {} as never,
    flags: 0,
    changedRegs: [],
    depth: 0,
    stack: [],
    heap: { heap_len: 0, cells: [], box_len: 0, boxes: [], result: null },
    rtNote: null,
    returned: null,
    fault: null,
    error: null,
  }

  /** The asm leg's part of the result `driver`'s switch stored. */
  const asmPartOf = ({ program }: Pick<ReturnType<typeof driver>, 'program'>): unknown => {
    const r = program()
    return r?.kind === 'result' ? r.legs[ASM_KEY] : r
  }
  /** A `result` with `part` as the asm leg's. */
  const resultWith = (part: unknown): RunReply => ({ kind: 'result', gen: 1, legs: { [ASM_KEY]: part } }) as never

  it("forwards asm-load, updates asm-listing state, and stores no asm part past an arm64 or error listing's", () => {
    const entry = freshSession()
    const loaded: unknown[] = []
    const page = driver(entry, {
      results: { results: noResults(), setProgram: () => {} },
      asm: {
        loaded: (target, state, error) => loaded.push({ target, state, error }),
      },
    })
    const { replies, drawn } = page
    const part = { part: 'the asm run' }
    /** Store `part` for the asm leg while it has a listing, as the worker's `result` does. */
    const counted = () => {
      entry.programs.set(ASM_KEY, { kind: 'listing', listing: SAMPLE_MC, config: X86_CFG, executable: true })
      replies.onReply(resultWith(part))
      expect(asmPartOf(page), 'precondition: its part').toBe(part)
    }
    replies.onReply({ kind: 'asm-load', target: 'x86-64', state: 'ready' })
    expect(loaded).toEqual([{ target: 'x86-64', state: 'ready', error: null }])
    expect(drawn()).toBe(1)

    counted()
    replies.onReply({
      kind: 'asm-listing',
      key: ASM_KEY,
      gen: 1,
      epoch: 0,
      listing: SAMPLE_MC,
      config: ARM64_CFG,
      executable: false,
      error: null,
    })
    expect(entry.programOf<'asm'>(ASM_KEY)).toEqual({
      kind: 'listing',
      listing: SAMPLE_MC,
      config: ARM64_CFG,
      executable: false,
    })
    expect(entry.leg(ASM_KEY).status).toEqual({ available: false, reason: '' })
    expect(asmPartOf(page)).toBeUndefined()

    counted()
    replies.onReply({
      kind: 'asm-listing',
      key: ASM_KEY,
      gen: 1,
      epoch: 0,
      listing: null,
      config: X86_CFG,
      executable: false,
      error: 'step failed',
    })
    expect(entry.programOf<'asm'>(ASM_KEY)).toEqual({ kind: 'error', error: 'step failed', config: X86_CFG })
    expect(entry.leg(ASM_KEY).status).toEqual({ available: false, reason: 'step failed' })
    expect(asmPartOf(page)).toBeUndefined()
    expect(drawn()).toBe(5)
  })

  it('drops hold, clears stale programs.asm, open panes and the stored part when its own asm-load fails', () => {
    const entry = freshSession()
    const asm = legState<typeof SAMPLE_ASM_FRAME>(true, 1_000_000)
    asm.hist.push(SAMPLE_ASM_FRAME, 256)
    const staleProgram = { kind: 'listing', listing: SAMPLE_MC, config: X86_CFG, executable: true } as const
    entry.legs.set(ASM_KEY, asm)
    entry.programs.set(ASM_KEY, staleProgram)
    asm.hold = { rewinding: false }
    const part = { status: 'asm readout' } as never
    const paneCalls: unknown[][] = []
    const panes = new PaneCollection()
    panes.add({
      id: 'asm-leaf',
      kind: 'asm',
      slot: new PaneSlot('asm'),
      host: { isConnected: true } as unknown as HTMLElement,
      pane: {
        render: () => {},
        setLayoutControls: () => {},
        setStepsShown: () => {},
        setLink: () => {},
        setFocus: () => {},
        setResult: () => {},
        setProgram: (p: unknown) => paneCalls.push(['program', p]),
      } as never,
    })

    const page = driver(entry, {
      panes,
      results: { results: noResults(), setProgram: () => {} },
      asm: { loaded: () => {} },
    })
    const { replies } = page
    replies.onReply(resultWith(part))
    expect(asmPartOf(page), 'precondition: the part stored').toBe(part)

    // Failure for another hovered target leaves active x86-64 hold, listing, and readout intact.
    replies.onReply({ kind: 'asm-load', target: 'arm64', state: 'failed', error: 'no arm64' })
    expect(asm.hold).toBeDefined()
    expect(asm.hist.length).toBe(1)
    expect(entry.programOf<'asm'>(ASM_KEY)).toEqual(staleProgram)
    expect(asmPartOf(page)).toBe(part)
    expect(paneCalls).toEqual([])

    replies.onReply({ kind: 'asm-load', target: 'x86-64', state: 'failed', error: 'offline' })
    expect(asm.hold).toBeUndefined()
    expect(asm.hist.length).toBe(0)
    expect(asm.status).toEqual({ available: false, reason: '' })
    expect(entry.programOf<'asm'>(ASM_KEY)).toBeNull()
    expect(asmPartOf(page)).toBeUndefined()
    expect(paneCalls).toEqual([['program', null]])

    // Also clears stale programs.asm and open panes when no hold was active.
    entry.programs.set(ASM_KEY, staleProgram)
    paneCalls.length = 0
    replies.onReply({ kind: 'asm-load', target: 'x86-64', state: 'failed', error: 'retry failed' })
    expect(entry.programOf<'asm'>(ASM_KEY)).toBeNull()
    expect(paneCalls).toEqual([['program', null]])
  })

  /** The asm leg holding one frame, played, beside the listing it plays: what each arm below takes the stepper from. */
  function playingAsm() {
    const entry = freshSession()
    const asm = legState<typeof SAMPLE_ASM_FRAME>(true, 1_000_000)
    asm.hist.push(SAMPLE_ASM_FRAME, 256)
    asm.playing = true
    const program = { kind: 'listing', listing: SAMPLE_MC, config: X86_CFG, executable: true } as const
    entry.legs.set(ASM_KEY, asm)
    entry.programs.set(ASM_KEY, program)
    const { replies } = driver(entry, {
      asm: { loaded: () => {} },
    })
    return { asm, replies }
  }

  it("stops the asm leg's play when its stepper throws", () => {
    const { asm, replies } = playingAsm()
    // `session-worker.ts`'s `stepperThrew`.
    replies.onReply({
      kind: 'asm-listing',
      key: ASM_KEY,
      gen: 1,
      epoch: 0,
      listing: null,
      config: X86_CFG,
      executable: false,
      error: 'the stepper threw',
    })
    expect(asm.playing).toBe(false)
  })

  /**
   * **NO PLAYING LEG IS KNOWN TO MEET THIS FAILURE**: the worker keeps a package it has loaded, and a choice of arm64
   * stops the play of the run left (`endPresses` in `view-legs.ts`). The case holds the arm to the rule the other two
   * follow, should one ever meet it.
   */
  it("stops the asm leg's play when its target's package fails to load", () => {
    const { asm, replies } = playingAsm()
    replies.onReply({ kind: 'asm-load', target: 'x86-64', state: 'failed', error: 'offline' })
    expect(asm.playing).toBe(false)
  })
})

describe('recompile hold for clif and asm', () => {
  const X86_CFG = { emitter: 'clif', target: 'x86-64', listing: 'as-built' } as const
  const ARM64_CFG = { emitter: 'clif', target: 'arm64', listing: 'as-built' } as const
  const OLD_MC = { target: 'x86-64', functions: [], rows: [] } as never
  const NEW_MC = { target: 'x86-64', functions: [], rows: [] } as never
  const OLD_ARM64 = { target: 'arm64', functions: [], rows: [] } as never
  const NEW_ARM64 = { target: 'arm64', functions: [], rows: [] } as never
  const ARM64 = defaultAsmKey(ARM64_CFG)
  const OLD_CLIF: ClifListing = { functions: [], rows: [] }
  const NEW_CLIF: ClifListing = { functions: [], rows: [] }
  const SAMPLE_ASM_FRAME = {
    step: 0,
    func: 0,
    offset: 0,
    next: 1,
    followRow: 1,
    pc: 0,
    regs: {} as never,
    flags: 0,
    changedRegs: [],
    depth: 0,
    stack: [],
    heap: { heap_len: 0, cells: [], box_len: 0, boxes: [], result: null },
    rtNote: null,
    returned: null,
    fault: null,
    error: null,
  }

  const fakePane = (setProgramCalls: unknown[]) => ({
    render: () => {},
    setLayoutControls: () => {},
    setStepsShown: () => {},
    setLink: () => {},
    setFocus: () => {},
    setResult: () => {},
    setProgram: (p: unknown) => setProgramCalls.push(p),
  })

  it('holds clif listing and frames across compiled and swaps atomically on first frames(clif)', () => {
    const entry = freshSession()
    const clif = entry.leg<'clif'>(CLIF_KEY)
    clif.status = { available: true, reason: '' }
    clif.gen = 1
    clif.epoch = 2
    clif.playing = true
    clif.running = true
    clif.pressedAhead.set(new PaneSlot('clif'), { button: '⏭', nth: 1 })
    clif.done = 'ended'
    clif.hist.push(FACT_95, clifFrameBytes(FACT_95))
    clif.hist.push(FACT_95, clifFrameBytes(FACT_95))
    entry.programs.set(CLIF_KEY, { listing: OLD_CLIF, level: 'as-built' })

    const paneCalls: unknown[] = []
    const panes = new PaneCollection()
    const clifPane = fakePane(paneCalls)
    panes.add({
      id: 'clif-0',
      kind: 'clif',
      slot: new PaneSlot('clif'),
      host: { isConnected: true } as unknown as HTMLElement,
      pane: clifPane as never,
    })
    const unseen: UnseenViews = new WeakSet()
    const stored: ProgramResult[] = []
    const { replies, drawn } = driver(entry, {
      panes,
      unseen,
      results: { results: { dataset: {} } as HTMLElement, setProgram: (r) => stored.push(r) },
    })

    const base = compiled(null, [])
    replies.onReply({
      ...base,
      gen: 2,
      statuses: {
        ...base.statuses,
        [DEFAULT_RXM_KEY]: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        [CLIF_KEY]: { available: true, reason: '', run: null, cap: null, total_steps: null },
      },
    })

    expect(entry.programOf<'clif'>(CLIF_KEY)).toEqual({ listing: OLD_CLIF, level: 'as-built' })
    expect(paneCalls).toEqual([])
    expect(clif.hist.length).toBe(2)
    expect(clif.done).toBe('ended')
    expect(clif.status).toEqual({ available: true, reason: '' })
    expect(clif.epoch).toBe(0)
    expect(clif.playing).toBe(false)
    expect(clif.running).toBe(false)
    expect(clif.pressedAhead.size).toBe(0)
    expect(clif.gen).toBe(1)
    expect(clif.hold).toEqual({ rewinding: false })
    expect(drawn()).toBe(1)

    // New-generation result while held must not leak previous generation's clif part.
    replies.onReply({
      kind: 'result',
      gen: 2,
      legs: {
        [LAMBDA_KEY]: 'λ',
        [DEFAULT_RXM_KEY]: 'rxm',
        [TM_KEY]: 'tm',
        [CLIF_KEY]: STEPPER_ABSENT,
        [ASM_KEY]: STEPPER_ABSENT,
      },
    } as never)
    expect(isCounted(stored[0] ?? null, CLIF_KEY)).toBe(false)

    replies.onReply({
      kind: 'clif-listing',
      key: CLIF_KEY,
      gen: 2,
      epoch: 0,
      listing: NEW_CLIF,
      level: 'as-built',
      error: null,
    })
    expect(entry.programOf<'clif'>(CLIF_KEY)).toEqual({ listing: OLD_CLIF, level: 'as-built' })
    expect(clif.hold?.landing).toEqual({
      gen: 2,
      epoch: 0,
      compiled: { listing: NEW_CLIF, level: 'as-built' },
    })
    expect(drawn()).toBe(2)

    clif.playing = true
    const replacement = { ...FACT_95, step: 1 }
    replies.onReply({
      kind: 'frames',
      key: 'clif:0:none',
      leg: 'clif',
      gen: 2,
      epoch: 0,
      frames: [replacement],
      done: null,
    })
    expect(clif.hold).toBeUndefined()
    expect(clif.playing).toBe(false)
    expect(clif.gen).toBe(2)
    expect(clif.hist.length).toBe(1)
    expect(clif.hist.current).toEqual(replacement)
    expect((entry.programOf<'clif'>(CLIF_KEY) as { listing: ClifListing }).listing).toBe(NEW_CLIF)
    expect(unseen.has(clifPane as never)).toBe(true)
    expect(paneCalls).toEqual([])
    expect(drawn()).toBe(3)
  })

  it('holds executable x86-64 asm listing and frames across compiled and swaps atomically on first frames(asm)', () => {
    const entry = freshSession()
    const asm = entry.leg<'asm'>(ASM_KEY)
    asm.status = { available: true, reason: '' }
    asm.gen = 1
    asm.epoch = 3
    asm.done = 'ended'
    asm.hist.push(SAMPLE_ASM_FRAME as never, 256)
    asm.hist.push(SAMPLE_ASM_FRAME as never, 256)
    entry.programs.set(ASM_KEY, { kind: 'listing', listing: OLD_MC, config: X86_CFG, executable: true })

    const paneCalls: unknown[] = []
    const panes = new PaneCollection()
    const asmPane = fakePane(paneCalls)
    panes.add({
      id: 'asm-0',
      kind: 'asm',
      slot: new PaneSlot('asm'),
      host: { isConnected: true } as unknown as HTMLElement,
      pane: asmPane as never,
    })
    const unseen: UnseenViews = new WeakSet()
    const { replies, drawn } = driver(entry, {
      panes,
      unseen,
      asm: { loaded: () => {} },
    })

    const base = compiled(null, [])
    replies.onReply({
      ...base,
      gen: 2,
      statuses: {
        ...base.statuses,
        [DEFAULT_RXM_KEY]: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        [ASM_KEY]: { available: true, reason: '', run: null, cap: null, total_steps: null },
      },
    })

    expect(entry.programOf<'asm'>(ASM_KEY)).toEqual({
      kind: 'listing',
      listing: OLD_MC,
      config: X86_CFG,
      executable: true,
    })
    expect(paneCalls).toEqual([])
    expect(asm.hist.length).toBe(2)
    expect(asm.epoch).toBe(0)
    expect(asm.gen).toBe(1)
    expect(asm.hold).toEqual({ rewinding: false })
    expect(drawn()).toBe(1)

    replies.onReply({
      kind: 'asm-listing',
      key: ASM_KEY,
      gen: 2,
      epoch: 0,
      listing: NEW_MC,
      config: X86_CFG,
      executable: true,
      error: null,
    })
    expect(asm.hold?.landing).toEqual({
      gen: 2,
      epoch: 0,
      compiled: { kind: 'listing', listing: NEW_MC, config: X86_CFG, executable: true },
    })
    expect(drawn()).toBe(1)

    const nextFrame = { ...SAMPLE_ASM_FRAME, step: 1 }
    replies.onReply({
      kind: 'frames',
      key: 'asm:0:none:x86-64',
      leg: 'asm',
      gen: 2,
      epoch: 0,
      frames: [nextFrame as never],
      done: null,
    })
    expect(asm.hold).toBeUndefined()
    expect(asm.gen).toBe(2)
    expect(asm.hist.length).toBe(1)
    expect(asm.hist.current).toEqual(nextFrame)
    expect(entry.programOf<'asm'>(ASM_KEY)).toEqual({
      kind: 'listing',
      listing: NEW_MC,
      config: X86_CFG,
      executable: true,
    })
    expect(unseen.has(asmPane as never)).toBe(true)
    expect(paneCalls).toEqual([])
    expect(drawn()).toBe(2)
  })

  /**
   * **THE HELD RING IS THE ONE THE RUN'S END LEFT**: a run that ended at a full cap put a copy of its newest frame with
   * nothing next in the ring, and the hold keeps that copy, not the frame the worker sent, through the new program's
   * `asm-listing`. The x86-64 case above pins the hold's end, at the new program's frames. The copy itself is pinned in
   * `a chunk that ends a leg at a full cap`, so nothing here reads it before `compiled`.
   */
  it('holds an executable x86-64 asm leg that ended at a full cap with its newest frame still marking nothing next', () => {
    const entry = freshSession()
    const asm = entry.leg<'asm'>(ASM_KEY)
    asm.status = { available: true, reason: '' }
    entry.programs.set(ASM_KEY, { kind: 'listing', listing: OLD_MC, config: X86_CFG, executable: true })
    const { replies } = driver(entry, {
      asm: { loaded: () => {} },
    })

    replies.onReply({
      kind: 'frames',
      key: 'asm:0:none:x86-64',
      leg: 'asm',
      gen: 1,
      epoch: 0,
      frames: [{ ...SAMPLE_ASM_FRAME, step: 6 } as never, { ...SAMPLE_ASM_FRAME, step: 7 } as never],
      done: 'stack-full',
    })

    const base = compiled(null, [])
    replies.onReply({
      ...base,
      gen: 2,
      statuses: {
        ...base.statuses,
        [DEFAULT_RXM_KEY]: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        [ASM_KEY]: { available: true, reason: '', run: null, cap: null, total_steps: null },
      },
    })

    expect({ hold: asm.hold, length: asm.hist.length, done: asm.done }).toEqual({
      hold: { rewinding: false },
      length: 2,
      done: 'stack-full',
    })
    const ended = { ...SAMPLE_ASM_FRAME, step: 7, next: null }
    expect(asm.hist.newest).toEqual(ended)

    replies.onReply({
      kind: 'asm-listing',
      key: ASM_KEY,
      gen: 2,
      epoch: 0,
      listing: NEW_MC,
      config: X86_CFG,
      executable: true,
      error: null,
    })
    expect(asm.hold?.landing).toEqual({
      gen: 2,
      epoch: 0,
      compiled: { kind: 'listing', listing: NEW_MC, config: X86_CFG, executable: true },
    })
    expect(asm.hist.newest).toEqual(ended)
  })

  it('holds non-executable arm64 asm listing across compiled and swaps directly on asm-listing(executable: false)', () => {
    const entry = freshSession()
    const asm = entry.leg<'asm'>(ASM_KEY)
    asm.status = { available: false, reason: '' }
    entry.programs.set(ASM_KEY, { kind: 'listing', listing: OLD_ARM64, config: ARM64_CFG, executable: false })

    const paneCalls: unknown[] = []
    const panes = new PaneCollection()
    const asmPane = fakePane(paneCalls)
    panes.add({
      id: 'asm-0',
      kind: 'asm',
      slot: new PaneSlot('asm'),
      host: { isConnected: true } as unknown as HTMLElement,
      pane: asmPane as never,
    })
    const unseen: UnseenViews = new WeakSet()
    const { replies, drawn } = driver(entry, {
      panes,
      unseen,
      asm: { loaded: () => {} },
    })

    const base = compiled(null, [])
    replies.onReply({
      ...base,
      gen: 2,
      statuses: {
        ...base.statuses,
        [DEFAULT_RXM_KEY]: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        [ASM_KEY]: { available: false, reason: '', run: null, cap: null, total_steps: null },
      },
    })

    expect(entry.programOf<'asm'>(ASM_KEY)).toEqual({
      kind: 'listing',
      listing: OLD_ARM64,
      config: ARM64_CFG,
      executable: false,
    })
    expect(paneCalls).toEqual([])
    expect(asm.epoch).toBe(0)
    expect(asm.hold).toEqual({ rewinding: false })
    expect(drawn()).toBe(1)

    replies.onReply({
      kind: 'asm-listing',
      key: ASM_KEY,
      gen: 2,
      epoch: 0,
      listing: NEW_ARM64,
      config: ARM64_CFG,
      executable: false,
      error: null,
    })

    expect(asm.hold).toBeUndefined()
    expect(entry.programOf<'asm'>(ASM_KEY)).toEqual({
      kind: 'listing',
      listing: NEW_ARM64,
      config: ARM64_CFG,
      executable: false,
    })
    expect((entry.programOf<'asm'>(ASM_KEY) as { listing: unknown }).listing).toBe(NEW_ARM64)
    expect(unseen.has(asmPane as never)).toBe(true)
    expect(paneCalls).toEqual([])
    expect(drawn()).toBe(2)

    // A status that can step is another target's, so `compiled` clears the arm64 listing rather than holding it.
    replies.onReply({
      ...base,
      gen: 3,
      statuses: {
        ...base.statuses,
        [DEFAULT_RXM_KEY]: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        [ASM_KEY]: { available: true, reason: '', run: null, cap: null, total_steps: null },
      },
    })
    expect(entry.programOf<'asm'>(ASM_KEY)).toBeNull()
    expect(asm.hold).toBeUndefined()
    expect(paneCalls).toEqual([null])
  })

  it('clears arm64 asm instead of holding while there is no asm view at compiled', () => {
    const entry = freshSession()
    const asm = entry.leg<'asm'>(ASM_KEY)
    asm.status = { available: false, reason: '' }
    entry.programs.set(ASM_KEY, { kind: 'listing', listing: OLD_ARM64, config: ARM64_CFG, executable: false })

    const paneCalls: unknown[] = []
    const panes = new PaneCollection()
    panes.add({
      id: 'asm-0',
      kind: 'asm',
      slot: new PaneSlot('asm'),
      host: { isConnected: true } as unknown as HTMLElement,
      pane: fakePane(paneCalls) as never,
    })

    const { replies } = driver(entry, {
      panes,
      asm: { loaded: () => {}, wanted: () => new Set() },
    })

    const base = compiled(null, [])
    replies.onReply({
      ...base,
      gen: 2,
      statuses: {
        ...base.statuses,
        [DEFAULT_RXM_KEY]: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        [ASM_KEY]: { available: false, reason: '', run: null, cap: null, total_steps: null },
      },
    })

    expect(entry.programOf<'asm'>(ASM_KEY)).toBeNull()
    expect(asm.hold).toBeUndefined()
    expect(paneCalls).toEqual([null])
  })

  it('clears nothing at a failed load of the target its asm views are leaving', () => {
    const entry = freshSession()
    const asm = entry.leg<'asm'>(ASM_KEY)
    asm.status = { available: true, reason: '' }
    asm.hist.push(SAMPLE_ASM_FRAME as never, 256)
    const shown = { kind: 'listing', listing: OLD_MC, config: X86_CFG, executable: true } as const
    entry.programs.set(ASM_KEY, shown)
    const calls: unknown[] = []
    const panes = new PaneCollection()
    panes.add({
      id: 'asm-0',
      kind: 'asm',
      slot: new PaneSlot('asm'),
      host: { isConnected: true } as unknown as HTMLElement,
      pane: {
        setProgram: (program: unknown) => calls.push(program),
      } as never,
    })
    const { replies } = driver(entry, { panes, asm: { loaded: () => {}, wanted: () => new Set([ARM64]) } })

    replies.onReply({ kind: 'asm-load', target: 'x86-64', state: 'failed', error: 'no network' })
    expect(entry.programOf<'asm'>(ASM_KEY)).toBe(shown)
    expect([asm.hist.length, asm.status.available]).toEqual([1, true])
    expect(calls).toEqual([])
  })

  it('clears each run of a target whose load failed that an asm view is to show, the first or not', () => {
    const entry = freshSession()
    const [built, optimized] = ['asm:0:none:x86-64', 'asm:0:speed:x86-64'] as const
    const shown = { kind: 'listing', listing: OLD_MC, config: X86_CFG, executable: true } as const
    for (const key of [built, optimized]) {
      entry.leg<'asm'>(key).status = { available: true, reason: '' }
      entry.programs.set(key, shown)
    }
    const wanted = new Set([ARM64, optimized])
    const { replies } = driver(entry, { asm: { loaded: () => {}, wanted: () => wanted } })
    replies.onReply({ kind: 'asm-load', target: 'x86-64', state: 'failed', error: 'no network' })
    expect([entry.programOf(built), entry.programOf(optimized)]).toEqual([shown, null])
  })

  it('leaves the views of a leg the compile did not ask for to the seed of the draw after it', () => {
    const entry = freshSession()
    const left = 'tm:0:binary:auto'
    entry.leg<'tm'>(left)
    entry.programs.set(left, { program: ONE_RULE_PROGRAM, tapeNames: ['T'] } as never)
    const pane = {} as never
    const panes = new PaneCollection()
    panes.add({
      id: 'tm-0',
      kind: 'tm',
      slot: new PaneSlot('tm', left),
      host: { isConnected: true } as unknown as HTMLElement,
      pane,
    })
    const unseen: UnseenViews = new WeakSet()
    const { replies } = driver(entry, { panes, unseen })
    replies.onReply(compiled(ONE_RULE_PROGRAM, ['TAPE']))
    expect(entry.programOf<'tm'>(left)).toBeNull()
    expect(unseen.has(pane)).toBe(true)
  })

  it('clears held clif and asm programs and rings on unavailable compile statuses, no-session, and worker-error', () => {
    const setupHeld = () => {
      const entry = freshSession()
      const clif = entry.leg<'clif'>(CLIF_KEY)
      clif.status = { available: true, reason: '' }
      clif.gen = 1
      clif.hist.push(FACT_95, clifFrameBytes(FACT_95))
      entry.programs.set(CLIF_KEY, { listing: OLD_CLIF, level: 'as-built' })

      const asm = entry.leg<'asm'>(ASM_KEY)
      asm.status = { available: true, reason: '' }
      asm.gen = 1
      asm.hist.push(SAMPLE_ASM_FRAME as never, 256)
      entry.programs.set(ASM_KEY, { kind: 'listing', listing: OLD_MC, config: X86_CFG, executable: true })

      const clifCalls: unknown[] = []
      const asmCalls: unknown[] = []
      const panes = new PaneCollection()
      panes.add({
        id: 'clif-0',
        kind: 'clif',
        slot: new PaneSlot('clif'),
        host: { isConnected: true } as unknown as HTMLElement,
        pane: fakePane(clifCalls) as never,
      })
      panes.add({
        id: 'asm-0',
        kind: 'asm',
        slot: new PaneSlot('asm'),
        host: { isConnected: true } as unknown as HTMLElement,
        pane: fakePane(asmCalls) as never,
      })
      const { replies } = driver(entry, {
        panes,
        asm: { loaded: () => {} },
        results: { results: { dataset: {} } as HTMLElement, setProgram: () => {} },
      })
      return { entry, clif, asm, clifCalls, asmCalls, replies }
    }

    // Declined statuses clear held listings and frames.
    {
      const { entry, clif, asm, clifCalls, asmCalls, replies } = setupHeld()
      replies.onReply(compiled(null, []))
      expect(entry.programOf<'clif'>(CLIF_KEY)).toBeNull()
      expect(entry.programOf<'asm'>(ASM_KEY)).toBeNull()
      expect(clif.hist.length).toBe(0)
      expect(asm.hist.length).toBe(0)
      expect(clif.hold).toBeUndefined()
      expect(asm.hold).toBeUndefined()
      expect(clifCalls).toEqual([null])
      expect(asmCalls).toEqual([null])
    }

    // Declined arm64 compile also clears held arm64 listing.
    {
      const entry = freshSession()
      const asm = entry.leg<'asm'>(ASM_KEY)
      entry.programs.set(ASM_KEY, { kind: 'listing', listing: OLD_ARM64, config: ARM64_CFG, executable: false })
      const asmCalls: unknown[] = []
      const panes = new PaneCollection()
      panes.add({
        id: 'asm-0',
        kind: 'asm',
        slot: new PaneSlot('asm'),
        host: { isConnected: true } as unknown as HTMLElement,
        pane: fakePane(asmCalls) as never,
      })
      const { replies } = driver(entry, {
        panes,
        asm: { loaded: () => {} },
      })
      replies.onReply(compiled(null, []))
      expect(entry.programOf<'asm'>(ASM_KEY)).toBeNull()
      expect(asm.hold).toBeUndefined()
      expect(asmCalls).toEqual([null])
    }

    // no-session and worker-error drop active holds and clear programs/rings.
    for (const errReply of [
      { kind: 'no-session', gen: 2, diagnostics: [] } as RunReply,
      { kind: 'worker-error', gen: 2, message: 'boom' } as RunReply,
    ]) {
      const { entry, clif, asm, clifCalls, asmCalls, replies } = setupHeld()
      const base = compiled(null, [])
      replies.onReply({
        ...base,
        gen: 2,
        statuses: {
          ...base.statuses,
          [DEFAULT_RXM_KEY]: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
          [CLIF_KEY]: { available: true, reason: '', run: null, cap: null, total_steps: null },
          [ASM_KEY]: { available: true, reason: '', run: null, cap: null, total_steps: null },
        },
      })
      expect(clif.hold).toBeDefined()
      expect(asm.hold).toBeDefined()

      replies.onReply(errReply)
      expect(entry.programOf<'clif'>(CLIF_KEY)).toBeNull()
      expect(entry.programOf<'asm'>(ASM_KEY)).toBeNull()
      expect(clif.hist.length).toBe(0)
      expect(asm.hist.length).toBe(0)
      expect(clif.hold).toBeUndefined()
      expect(asm.hold).toBeUndefined()
      expect(clifCalls).toEqual([null])
      expect(asmCalls).toEqual([null])
    }
  })

  const CLIF_O2_KEY = 'clif:7ff:speed'
  const ASM_O2_KEY = 'asm:7ff:speed:x86-64'
  const X86_O2_CFG = { ...X86_CFG, listing: 'optimized' } as const

  /** Generation 2's `compiled`, in which the rxm leg and the leg under each of `keys` can run. */
  const edited = (...keys: LegKey[]): RunReply => {
    const base = compiled(null, [])
    const runs = { available: true, reason: '', run: null, cap: null, total_steps: null } as const
    return {
      ...base,
      gen: 2,
      statuses: { ...base.statuses, ...Object.fromEntries([DEFAULT_RXM_KEY, ...keys].map((key) => [key, runs])) },
    }
  }

  /** What a view on `key` has to show, its ring told by its length and newest step, and whether the leg is held. */
  const shown = (entry: Session, key: LegKey) => {
    const leg = entry.leg<'clif'>(key)
    return {
      program: entry.programOf(key),
      frames: leg.hist.length,
      newest: leg.hist.newest?.step ?? null,
      held: isLegHeld(leg),
    }
  }

  const clifProgram = (text: string) =>
    ({ listing: { functions: [], rows: [{ text }] } as never, level: 'as-built' }) as const satisfies ClifCompiled
  const asmProgram = (text: string, config: AsmConfig) =>
    ({
      kind: 'listing',
      listing: { target: config.target, functions: [], rows: [{ text }] } as never,
      config,
      executable: config.target === 'x86-64',
    }) as const satisfies AsmCompiled

  /** Two legs of `kind`, under -O0 and -O2, held across an edit: `old` is what each has to show from before it. */
  function twoHeld(kind: 'clif' | 'asm') {
    const entry = freshSession()
    const [o0, o2] = kind === 'clif' ? ([CLIF_KEY, CLIF_O2_KEY] as const) : ([ASM_KEY, ASM_O2_KEY] as const)
    const program = (key: LegKey, text: string) =>
      kind === 'clif' ? clifProgram(text) : asmProgram(text, key === o0 ? X86_CFG : X86_O2_CFG)
    const frame = (step: number) => ({ ...(kind === 'clif' ? FACT_95 : SAMPLE_ASM_FRAME), step }) as never
    for (const [key, steps] of [
      [o0, [11, 12]],
      [o2, [31, 32, 33]],
    ] as const) {
      const leg = entry.leg(key)
      leg.gen = 1
      for (const step of steps) leg.hist.push(frame(step), 1)
      entry.programs.set(key, program(key, `old ${key}`))
    }
    const { replies } = driver(entry)
    replies.onReply(edited(o0, o2))
    return {
      replies,
      o0,
      o2,
      program,
      frame,
      both: () => [shown(entry, o0), shown(entry, o2)],
      old: [
        { program: program(o0, `old ${o0}`), frames: 2, newest: 12, held: true },
        { program: program(o2, `old ${o2}`), frames: 3, newest: 33, held: true },
      ],
    }
  }

  it.each(['clif', 'asm'] as const)("an edit holds both %s legs until each one's own listing lands", (kind) => {
    const { replies, o0, o2, program, frame, both, old } = twoHeld(kind)
    const land = (key: LegKey, step: number) => {
      const at = { key, gen: 2, epoch: 0 }
      replies.onReply({ ...program(key, `new ${key}`), ...at, kind: `${kind}-listing`, error: null } as never)
      replies.onReply({ ...at, kind: 'frames', leg: kind, frames: [frame(step)], done: null })
    }
    const landed = [
      { program: program(o0, `new ${o0}`), frames: 1, newest: 1, held: false },
      { program: program(o2, `new ${o2}`), frames: 1, newest: 3, held: false },
    ]

    expect(both(), 'after the edit').toEqual(old)
    land(o2, 3)
    expect(both(), 'after the -O2 listing').toEqual([old[0], landed[1]])
    land(o0, 1)
    expect(both(), 'after the -O0 listing').toEqual(landed)
  })

  it('an edit holds an arm64 listing whose flags no rxm view has', () => {
    const entry = freshSession()
    const O2_CFG = { ...ARM64_CFG, listing: 'optimized' } as const
    const o0 = defaultAsmKey(ARM64_CFG)
    const o2 = 'asm:7ff:speed:arm64'
    for (const [key, config] of [
      [o0, ARM64_CFG],
      [o2, O2_CFG],
    ] as const) {
      entry.ensureLeg(key)
      entry.programs.set(key, asmProgram(`old ${key}`, config))
    }
    const { replies } = driver(entry)
    const both = () => [shown(entry, o0), shown(entry, o2)]
    const listed = { frames: 0, newest: null }
    const old = [
      { ...listed, program: asmProgram(`old ${o0}`, ARM64_CFG), held: true },
      { ...listed, program: asmProgram(`old ${o2}`, O2_CFG), held: true },
    ]

    const rxm: RxmStatus = { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 }
    replies.onReply({
      ...compiled(null, []),
      gen: 2,
      statuses: {
        [DEFAULT_RXM_KEY]: rxm,
        [o0]: asmCompileStatus(rxm, ARM64_CFG),
        [o2]: asmCompileStatus(rxm, O2_CFG),
      },
    })
    expect(both(), 'after the edit').toEqual(old)
    const next = asmProgram(`new ${o2}`, O2_CFG)
    replies.onReply({ ...next, kind: 'asm-listing', key: o2, gen: 2, epoch: 0, error: null })
    expect(both(), 'after the -O2 listing').toEqual([old[0], { ...listed, program: next, held: false }])
  })

  it("an error listing for one asm leg ends that leg's hold alone", () => {
    const { replies, o2, both, old } = twoHeld('asm')
    expect(both(), 'after the edit').toEqual(old)
    const refused = { config: X86_O2_CFG, error: 'no machine code' }
    replies.onReply({ ...refused, kind: 'asm-listing', key: o2, gen: 2, epoch: 0, listing: null, executable: false })
    expect(both(), 'after the refusal').toEqual([
      old[0],
      { program: { kind: 'error', ...refused }, frames: 0, newest: null, held: false },
    ])
  })

  it('keeps — recompiling in legControlState across generations without surfacing not run or stale pending', () => {
    const port = fakePort()
    const client = new SessionClient(port, () => undefined, noRepaint)
    const entry = freshSession()
    const clif = entry.leg<'clif'>(CLIF_KEY)
    clif.status = { available: true, reason: '' }
    const gen1 = client.supersede()
    port.deliver({ ...compiled(null, []), gen: gen1 })
    clif.gen = gen1
    clif.hist.push(FACT_95, clifFrameBytes(FACT_95))
    clif.hist.push(FACT_95, clifFrameBytes(FACT_95))
    clif.pending = 42
    entry.programs.set(CLIF_KEY, { listing: OLD_CLIF, level: 'as-built' })
    const withClient: Session = { ...entry, client }
    const { replies } = driver(withClient)

    const gen2 = client.supersede()
    expect(client.awaitingRun).toBe(true)
    const base = compiled(null, [])
    port.deliver({
      ...base,
      gen: gen2,
      statuses: {
        ...base.statuses,
        [DEFAULT_RXM_KEY]: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        [CLIF_KEY]: { available: true, reason: '', run: null, cap: null, total_steps: null },
      },
    })
    replies.onReply({
      ...base,
      gen: gen2,
      statuses: {
        ...base.statuses,
        [DEFAULT_RXM_KEY]: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        [CLIF_KEY]: { available: true, reason: '', run: null, cap: null, total_steps: null },
      },
    })
    expect(client.awaitingRun, 'precondition: compiled cleared awaitingRun').toBe(false)

    const controls = legControlState(client, clif, new PaneSlot('clif'))
    expect(controls.recompiling).toBe(true)
    expect(controls.stepText).toContain('— recompiling')
    expect(controls.stepText).not.toContain('not run')
    expect(controls.stepText).not.toContain('42')
    expect(controls.stepText).not.toContain('from the link')
  })

  it('suppresses cross-generation runningFocus in draw() while clif/asm are held across generations', () => {
    const port = fakePort()
    const client = new SessionClient(port, () => undefined, noRepaint)
    const entry = freshSession()
    const clif = entry.leg<'clif'>(CLIF_KEY)
    clif.status = { available: true, reason: '' }
    const gen1 = client.supersede()
    port.deliver({ ...compiled(null, []), gen: gen1 })
    clif.gen = gen1
    clif.hist.push({ ...FACT_95, pc: 0 }, clifFrameBytes(FACT_95))
    clif.hold = { rewinding: false }
    entry.programs.set(CLIF_KEY, { listing: OLD_CLIF, level: 'as-built' })

    const gen2 = client.supersede()
    port.deliver({ ...compiled(null, []), gen: gen2 })

    const session: Session = { ...entry, client }

    const index = indexOfNode99({ 'tm:0:unary:auto': new Int32Array() }, { 'rxm:0': Int32Array.of(99) })

    const focusCalls: number[][] = []
    const hereCalls: Record<string, boolean>[] = []
    const panes = new PaneCollection()
    panes.add({
      id: 'clif-0',
      kind: 'clif',
      slot: new PaneSlot('clif'),
      host: { isConnected: true } as unknown as HTMLElement,
      pane: {
        render: () => {},
        setLayoutControls: () => {},
        setStepsShown: () => {},
        setLink: () => {},
        setFocus: (rows: number[]) => focusCalls.push(rows),
        setResult: () => {},
      } as never,
    })

    const links = {
      index,
      linkable: true,
      link: { node: 99, origin: 'source' as const },
      drawLink: (_l: unknown, here: Record<string, boolean>) => hereCalls.push(here),
    } as unknown as LinkWiring

    const draw = createDraw({
      view: () => ({ dispatch: () => {}, state: EditorState.create() }) as unknown as EditorView,
      session,
      panes,
      links,
      trees: new LambdaTrees({ gen: gen2, awaitingRun: false, tree: () => undefined }),
      unseen: new WeakSet(),
      seedPane: () => {},
      leaves: () => 1,
      sourceAvailable: () => true,
      arranged: () => true,
      readout: { show: () => {} },
      program: () => null,
      entries: () => [],
      resultsKey: keyOf,
      stepsInView: () => true,
      stage: () => false,
      stepBar: { update: () => {} },
      heads: { report: () => {} },
    })

    draw()
    expect(focusCalls).toEqual([[]])
    expect(hereCalls.at(-1)?.clif).toBe(false)

    // Once the replacement frames land (hold cleared, leg.gen === client.gen), focus resolves against the new
    // LinkIndex.
    delete clif.hold
    clif.gen = gen2
    draw()
    expect(focusCalls).toEqual([[], [0]])
    expect(hereCalls.at(-1)?.clif).toBe(true)
  })
})

/** A leg's running focus is the construct its own run is at (Plan 5c's dual-focus design §4.2). */
describe('the running focus of two views of one kind under different keys', () => {
  it('marks in each view the construct its own run is at, in the rows of its own lowering', () => {
    const entry = freshSession()
    const views = [
      { id: 'clif-0', key: CLIF_KEY, focus: [] as number[][] },
      { id: 'clif-1', key: 'clif:1f:speed', focus: [] as number[][] },
    ]
    const panes = new PaneCollection()
    for (const [pc, v] of views.entries()) {
      const leg = legState<ClifState>(true, 1_000_000)
      leg.hist.push({ ...FACT_95, pc }, clifFrameBytes(FACT_95))
      entry.legs.set(v.key, leg)
      panes.add({
        id: v.id,
        kind: 'clif',
        slot: new PaneSlot('clif', v.key),
        host: { isConnected: true } as unknown as HTMLElement,
        pane: {
          render: () => {},
          setLayoutControls: () => {},
          setStepsShown: () => {},
          setFocus: (rows: number[]) => v.focus.push(rows),
          setResult: () => {},
        } as never,
      })
    }
    // THE FIRST VIEW'S RUN IS AT CONSTRUCT 99 AND THE SECOND'S AT 98, whose rows differ between the two lowerings.
    const index = new LinkIndex({
      lambdaText: 'x',
      lambdaCut: null,
      lambdaSpanStart: new Uint32Array(),
      lambdaSpanEnd: new Uint32Array(),
      lambdaSpanClass: new Uint8Array(),
      lambdaNodeStart: new Uint32Array(),
      lambdaNodeEnd: new Uint32Array(),
      lambdaNodeId: new Uint32Array(),
      sourceNodeStart: Uint32Array.of(0, 1),
      sourceNodeEnd: Uint32Array.of(1, 2),
      sourceNodeId: Uint32Array.of(99, 98),
      tmOwners: {},
      rxmOwners: { [DEFAULT_RXM_KEY]: Int32Array.of(99, 98), 'rxm:1f': Int32Array.of(99, 98, 98) },
    })
    const draw = createDraw({
      view: () => ({ dispatch: () => {}, state: EditorState.create() }) as unknown as EditorView,
      session: entry,
      panes,
      links: { index, linkable: true, link: null, drawLink: () => {} } as unknown as LinkWiring,
      trees: new LambdaTrees({ gen: 0, awaitingRun: false, tree: () => undefined }),
      unseen: new WeakSet(),
      seedPane: () => {},
      leaves: () => 2,
      sourceAvailable: () => true,
      arranged: () => true,
      readout: { show: () => {} },
      program: () => null,
      entries: () => [],
      resultsKey: keyOf,
      stepsInView: () => true,
      stage: () => false,
      stepBar: { update: () => {} },
      heads: { report: () => {} },
    })

    draw()
    expect(views.map((v) => v.focus)).toEqual([[[0]], [[1, 2]]])
    // WHICHEVER OF THE TWO WAS FOCUSED LAST.
    panes.markActive('clif-1')
    draw()
    expect(views.map((v) => v.focus.at(-1))).toEqual([[0], [1, 2]])
  })
})

/** With no view of an rxm or TM run on the page, the link line answers for the runs the results line has of its own. */
it.each([
  ['the results line’s own runs where no view shows one', false],
  ['the rxm run an llvm view is built from, where that is the page’s only view of one', true],
])('the link line reads a construct in %s', (_, shown) => {
  const [rxm, tm] = ['rxm:1f', 'tm:1f:binary:8']
  const links: unknown[] = []
  const session = freshSession()
  const panes = new PaneCollection()
  if (shown) {
    session.legs.set('llvm:1f', legState<LlvmState>(true, 1_000_000))
    panes.add({
      id: 'llvm-0',
      kind: 'llvm',
      slot: new PaneSlot('llvm', 'llvm:1f'),
      host: { isConnected: true } as unknown as HTMLElement,
      pane: { render() {}, setLayoutControls() {}, setStepsShown() {}, setFocus() {}, setResult() {} } as never,
    })
  }
  const draw = createDraw({
    view: () => ({ dispatch: () => {}, state: EditorState.create() }) as unknown as EditorView,
    session,
    panes,
    links: {
      index: indexOfNode99({ [tm]: Int32Array.of(-1, 99) }, { [rxm]: Int32Array.of(99, -1, 99) }),
      linkable: true,
      link: { node: 99, origin: 'source' as const },
      drawLink: (l: unknown) => links.push(l),
    } as unknown as LinkWiring,
    trees: new LambdaTrees({ gen: 0, awaitingRun: false, tree: () => undefined }),
    unseen: new WeakSet(),
    seedPane: () => {},
    leaves: () => 1,
    sourceAvailable: () => true,
    arranged: () => true,
    readout: { show: () => {} },
    program: () => null,
    entries: () => [],
    resultsKey: (leg) => (leg === 'tm' ? tm : shown ? DEFAULT_RXM_KEY : rxm),
    stepsInView: () => true,
    stage: () => false,
    stepBar: { update: () => {} },
    heads: { report: () => {} },
  })
  draw()
  expect(links).toEqual([expect.objectContaining({ instrs: [0, 2], states: [1] })])
})

/** The run and module of an llvm view on the page, across a recompile and what follows it. */
describe('an llvm leg across a recompile', () => {
  const OLD: LlvmCompiled = { program: LLVM_PROGRAM }
  const NEW: LlvmProgram = { ...LLVM_PROGRAM, temps_room: 3 }

  /** Generation 1's run of nine steps, standing at step 5, its module on the page in one view. */
  function shown() {
    const entry = freshSession()
    const llvm = legState<LlvmState>(true, 1_000_000)
    llvm.gen = 1
    llvm.done = 'ended'
    for (let step = 0; step <= 8; step += 1) llvm.hist.push(llvmFrame({ step }), 1)
    llvm.hist.seek(5)
    entry.legs.set(DEFAULT_LLVM_KEY, llvm)
    entry.programs.set(DEFAULT_LLVM_KEY, OLD)
    const told: unknown[] = []
    const slot = new PaneSlot('llvm')
    const panes = new PaneCollection()
    const pane = { setProgram: (p: unknown) => told.push(p) } as never
    const unseen: UnseenViews = new WeakSet()
    panes.add({
      id: 'llvm-0',
      kind: 'llvm',
      slot,
      host: { isConnected: true } as unknown as HTMLElement,
      pane,
    })
    const page = driver(entry, { panes, unseen, results: { results: noResults(), setProgram: () => {} } })
    return { entry, llvm, told, slot, panes, seeds: () => unseen.has(pane), ...page }
  }

  /** Generation 2's `compiled`, its llvm leg able to run or not. */
  const recompiled = (runs: boolean): RunReply => {
    const base = compiled(null, [])
    const status = runs ? { ...NO_RXM, available: true, reason: '' } : NO_RXM
    return { ...base, gen: 2, statuses: { ...base.statuses, [DEFAULT_LLVM_KEY]: llvmCompileStatus(status) } }
  }
  const listing: RunReply = {
    kind: 'llvm-listing',
    key: DEFAULT_LLVM_KEY,
    gen: 2,
    epoch: 0,
    program: NEW,
    error: null,
  }
  const chunk = (steps: number[], done: RecordEnd | null = null): RunReply => ({
    kind: 'frames',
    key: DEFAULT_LLVM_KEY,
    leg: 'llvm',
    gen: 2,
    epoch: 0,
    frames: steps.map((step) => llvmFrame({ step, pc: 7 })),
    done,
  })

  it('keeps its old module and marks until the first new frames, then changes both at once', () => {
    const { entry, llvm, seeds, replies } = shown()
    replies.onReply(recompiled(true))
    expect(entry.programOf(DEFAULT_LLVM_KEY)).toBe(OLD)
    expect([llvm.hist.length, llvm.hist.currentStep]).toEqual([9, 5])
    replies.onReply(listing)
    expect(entry.programOf(DEFAULT_LLVM_KEY), 'the new listing waits for its frames').toBe(OLD)
    expect([llvm.hist.length, llvm.hist.currentStep]).toEqual([9, 5])
    expect(seeds()).toBe(false)

    replies.onReply(chunk([0, 1]))
    expect(entry.programOf(DEFAULT_LLVM_KEY)).toEqual({ program: NEW })
    expect([llvm.hist.length, llvm.hist.current?.pc, llvm.hold]).toEqual([2, 7, undefined])
    expect(seeds(), 'the next draw gives the view the new module').toBe(true)
  })

  it('empties at a `compiled` whose leg cannot run, a `no-session` and a `worker-error`', () => {
    for (const reply of [
      recompiled(false),
      { kind: 'no-session', gen: 2, diagnostics: [] } as RunReply,
      { kind: 'worker-error', gen: 2, message: 'boom' } as RunReply,
    ]) {
      const { entry, llvm, told, replies } = shown()
      replies.onReply(reply)
      expect([entry.programOf(DEFAULT_LLVM_KEY), llvm.hist.length], reply.kind).toEqual([null, 0])
      expect(told, reply.kind).toEqual([null])
    }
  })

  /** A view closed as the worker posted its part: a stored part would stand with nothing to step it. */
  it('stores no part of a result for a leg whose module the page does not have', () => {
    const { entry, replies, program } = shown()
    const result: RunReply = { kind: 'result', gen: 1, legs: { [DEFAULT_LLVM_KEY]: 'llvm' }, curried: false } as never
    replies.onReply(result)
    expect(program(), 'precondition').toMatchObject({ legs: { [DEFAULT_LLVM_KEY]: 'llvm' } })
    entry.programs.delete(DEFAULT_LLVM_KEY)
    replies.onReply(result)
    expect(program()).toMatchObject({
      kind: 'result',
      legs: expect.not.objectContaining({ [DEFAULT_LLVM_KEY]: 'llvm' }),
    })
  })

  /**
   * The stops of the view that shows the run are what the head goes back by (`resetLegs`), and not those of a view of it
   * in another arrangement, which the page does not show.
   */
  it('takes a head that ⏭ left between two stops back to the last one of the view on screen', () => {
    const { llvm, slot, panes, replies } = shown()
    slot.setStops(({ step }) => step < 3 || step > 6)
    const parked = new PaneSlot('llvm')
    parked.setStops(({ step }) => step < 1 || step > 6)
    const host = { isConnected: false } as unknown as HTMLElement
    panes.add({ id: 'pane-7', kind: 'llvm', slot: parked, host, pane: { setProgram: () => {} } as never })
    llvm.running = true
    replies.onReply(recompiled(true))
    expect([llvm.hist.length, llvm.hist.currentStep]).toEqual([9, 2])
  })

  it('says why in place of the module once its stepper has thrown, and leaves the results line', () => {
    const { entry, llvm, seeds, replies, program } = shown()
    replies.onReply({ kind: 'result', gen: 1, legs: { [DEFAULT_LLVM_KEY]: 'llvm' }, curried: false } as never)
    expect(program(), 'precondition').toMatchObject({ kind: 'result', legs: { [DEFAULT_LLVM_KEY]: 'llvm' } })
    replies.onReply({
      kind: 'llvm-listing',
      key: DEFAULT_LLVM_KEY,
      gen: 1,
      epoch: 0,
      program: null,
      error: 'the stepper threw',
      trapped: 'running',
    })
    expect(entry.programOf(DEFAULT_LLVM_KEY)).toEqual({ error: 'the stepper threw', trapped: 'running' })
    expect(seeds()).toBe(true)
    expect([llvm.playing, llvm.running]).toEqual([false, false])
    const stored = program()
    expect(stored?.kind === 'result' && DEFAULT_LLVM_KEY in stored.legs).toBe(false)
  })
})

/**
 * **A REPLY IS FOR THE LEG ITS KEY NAMES AND NO OTHER**, so two legs of a kind can be held at once, and one the page has
 * dropped takes nothing from the replies the worker posted for it before it heard. No reply makes a leg either: the page
 * holds one for every key it asks for before it asks.
 */
describe("a reply's leg, found by its exact key", () => {
  const ONE_PASS_RXM = 'rxm:1'
  const O2_RXM = 'rxm:7ff'
  const O2_TM = 'tm:7ff:binary:auto'
  const X86_OPT_KEY = defaultAsmKey({ emitter: 'clif', target: 'x86-64', listing: 'optimized' })
  const ARM64_KEY = defaultAsmKey({ emitter: 'clif', target: 'arm64', listing: 'as-built' })
  const CLIF_OPT_KEY = defaultClifKey('optimized')
  const SAMPLE_MC = { target: 'x86-64', functions: [], rows: [] } as never
  const SAMPLE_ASM_FRAME = {
    step: 0,
    func: 0,
    offset: 0,
    next: null,
    followRow: 1,
    pc: 0,
    regs: {} as never,
    flags: 0,
    changedRegs: [],
    depth: 0,
    stack: [],
    heap: { heap_len: 0, cells: [], box_len: 0, boxes: [], result: null },
    rtNote: null,
    returned: { Value: { text: '42' } },
    fault: null,
    error: null,
  }
  /** Of each stepper: a view's run and the one it goes to, what its listing reply says, and a frame its run ends on. */
  const STEPPERS = {
    clif: {
      keys: [CLIF_KEY, CLIF_OPT_KEY],
      listing: { kind: 'clif-listing', listing: { functions: [], rows: [] }, level: 'optimized' },
      frame: FACT_95,
    },
    asm: {
      keys: [ASM_KEY, X86_OPT_KEY],
      listing: {
        kind: 'asm-listing',
        listing: SAMPLE_MC,
        config: { emitter: 'clif', target: 'x86-64', listing: 'optimized' },
        executable: true,
      },
      frame: SAMPLE_ASM_FRAME,
    },
    llvm: {
      keys: [DEFAULT_LLVM_KEY, 'llvm:7ff'],
      listing: { kind: 'llvm-listing', program: LLVM_PROGRAM },
      frame: llvmFrame({ next: null, returned: '%t0' }),
    },
  } as const

  const rxmStatus = (total: number): RxmStatus => ({
    available: true,
    reason: '',
    run: 'Running',
    cap: null,
    total_steps: total,
  })
  const tmStatus = (total: number) =>
    ({ available: true, reason: '', width: 8, run: null, total_steps: total }) as const
  /** The legs of the last result `page`'s switch stored. */
  const storedLegs = (page: Pick<ReturnType<typeof driver>, 'program'>) => {
    const r = page.program()
    return r?.kind === 'result' ? r.legs : r
  }

  it('frames for a dropped leg reach no other leg of its kind', () => {
    const entry = freshSession()
    const rxm = entry.leg<'rxm'>(DEFAULT_RXM_KEY)
    rxm.hist.push(frameOf({ step: 7 }), 1)
    const { replies, drawn } = driver(entry)

    replies.onReply({
      kind: 'frames',
      key: O2_RXM,
      leg: 'rxm',
      gen: 1,
      epoch: 0,
      frames: [frameOf({ step: 1 })],
      done: 'ended',
    })
    expect({ length: rxm.hist.length, done: rxm.done, gen: rxm.gen, drawn: drawn() }).toEqual({
      length: 1,
      done: null,
      gen: 0,
      drawn: 0,
    })
    expect(entry.legs.has(O2_RXM)).toBe(false)
  })

  it('a leg-ready for a dropped leg does not bring it back', () => {
    const entry = freshSession()
    const index = indexOfNode99({}, {})
    const { replies, drawn } = driver(entry, { index })

    replies.onReply({
      kind: 'leg-ready',
      key: O2_RXM,
      leg: 'rxm',
      gen: 1,
      epoch: 0,
      status: rxmStatus(55),
      program: { program: FACT3 },
      capped: false,
      owner: Int32Array.of(99),
      first: frameOf({ pc: 17 }),
    })
    expect(entry.legs.has(O2_RXM)).toBe(false)
    expect(entry.programs.has(O2_RXM)).toBe(false)
    expect(index.instrsFor(O2_RXM, 99), 'no owner column for it').toEqual([])
    expect(drawn()).toBe(0)
  })

  it('an llvm listing for a leg the page dropped writes no owner column and is not stored', () => {
    const entry = freshSession()
    const index = indexOfNode99({}, {})
    const { replies, drawn } = driver(entry, { index })
    replies.onReply({
      kind: 'llvm-listing',
      key: 'llvm:7ff',
      gen: 1,
      epoch: 0,
      program: LLVM_PROGRAM,
      error: null,
      rxmOwner: Int32Array.of(99),
    })
    expect({
      held: entry.legs.has('llvm:7ff'),
      owned: index.instrsFor(O2_RXM, 99),
      listing: entry.programs.has('llvm:7ff'),
      drawn: drawn(),
    }).toEqual({ held: false, owned: [], listing: false, drawn: 0 })
  })

  it('compiled fills two rxm legs and two TM legs under their own keys', () => {
    const entry = freshSession()
    entry.ensureLeg(O2_RXM)
    entry.ensureLeg(O2_TM)
    const held = [...entry.legs.keys()]
    const { replies } = driver(entry)
    const base = compiled(ONE_RULE_PROGRAM, ['TAPE'])
    const o2Tm: TmProgram = { ...ONE_RULE_PROGRAM, states: [] }

    replies.onReply({
      ...base,
      statuses: {
        ...base.statuses,
        [ONE_PASS_RXM]: rxmStatus(1),
        [DEFAULT_RXM_KEY]: rxmStatus(84),
        [O2_RXM]: rxmStatus(57),
        [TM_KEY]: tmStatus(18_574),
        [O2_TM]: tmStatus(2_870),
      },
      programs: {
        ...base.programs,
        [ONE_PASS_RXM]: { program: FACT3 },
        [O2_TM]: { program: o2Tm, tapeNames: ['REG'] },
      },
      first: {
        ...base.first,
        [ONE_PASS_RXM]: frameOf({ pc: 1 }),
        [DEFAULT_RXM_KEY]: frameOf({ pc: 2 }),
        [O2_RXM]: frameOf({ pc: 3 }),
      },
    })

    const totals = Object.fromEntries(
      [DEFAULT_RXM_KEY, O2_RXM, TM_KEY, O2_TM].map((key) => [key, entry.leg(key).total]),
    )
    expect(totals).toEqual({ [DEFAULT_RXM_KEY]: 84, [O2_RXM]: 57, [TM_KEY]: 18_574, [O2_TM]: 2_870 })
    expect([DEFAULT_RXM_KEY, O2_RXM].map((key) => entry.leg<'rxm'>(key).hist.newest?.pc)).toEqual([2, 3])
    expect([TM_KEY, O2_TM].map((key) => entry.programOf<'tm'>(key)?.program)).toEqual([ONE_RULE_PROGRAM, o2Tm])
    expect([...entry.legs.keys()], 'no leg for the key the page dropped').toEqual(held)
    expect(entry.programs.has(ONE_PASS_RXM)).toBe(false)
  })

  it('a result keeps the part of every leg the page holds, and no other', () => {
    const entry = freshSession()
    entry.ensureLeg(O2_RXM)
    const page = driver(entry, { results: { results: noResults(), setProgram: () => {} } })
    page.replies.onReply({
      kind: 'result',
      gen: 1,
      legs: { [DEFAULT_RXM_KEY]: 'as asked', [O2_RXM]: 'at -O2', [ONE_PASS_RXM]: 'dropped' },
      curried: false,
    } as never)
    expect(storedLegs(page)).toEqual({ [DEFAULT_RXM_KEY]: 'as asked', [O2_RXM]: 'at -O2' })
  })

  it("each rxm row ends at its own run's length", () => {
    const entry = freshSession()
    entry.leg(DEFAULT_RXM_KEY).total = 84
    entry.leg(O2_RXM).total = 57
    const page = driver(entry, { results: { results: noResults(), setProgram: () => {} } })
    page.replies.onReply({ kind: 'result', gen: 1, legs: {}, curried: false })
    expect(page.program()).toMatchObject({ rxmCompiled: { 'rxm:0': 84, 'rxm:7ff': 57 } })
    const r = page.program()
    expect(Object.keys(r?.kind === 'result' ? r.rxmCompiled : {})).toEqual([DEFAULT_RXM_KEY, O2_RXM])
  })

  it('a failed arm64 load clears no x86-64 leg', () => {
    const entry = freshSession()
    const x86 = entry.leg<'asm'>(ASM_KEY)
    x86.hist.push(SAMPLE_ASM_FRAME, 256)
    const x86Program = { kind: 'listing', listing: SAMPLE_MC, config: DEFAULT_ASM_CONFIG, executable: true } as const
    entry.programs.set(ASM_KEY, x86Program)
    entry.ensureLeg(ARM64_KEY)
    entry.programs.set(ARM64_KEY, {
      kind: 'listing',
      listing: SAMPLE_MC,
      config: { ...DEFAULT_ASM_CONFIG, target: 'arm64' },
      executable: false,
    })
    const told: string[] = []
    const panes = new PaneCollection()
    for (const key of [ASM_KEY, ARM64_KEY]) {
      panes.add({
        id: key,
        kind: 'asm',
        slot: new PaneSlot('asm', key),
        host: { isConnected: true } as unknown as HTMLElement,
        pane: { setProgram: () => told.push(`${key} program`) } as never,
      })
    }
    const page = driver(entry, { panes, results: { results: noResults(), setProgram: () => {} } })
    page.replies.onReply({ kind: 'result', gen: 1, legs: { [ASM_KEY]: 'x86-64 part' } } as never)

    page.replies.onReply({ kind: 'asm-load', target: 'arm64', state: 'failed', error: 'offline' })
    expect(entry.programOf<'asm'>(ASM_KEY)).toBe(x86Program)
    expect(x86.hist.length).toBe(1)
    expect(storedLegs(page)).toEqual({ [ASM_KEY]: 'x86-64 part' })
    expect(entry.programOf<'asm'>(ARM64_KEY)).toBeNull()
    expect(told).toEqual([`${ARM64_KEY} program`])
  })

  it('a reason in place of a listing takes out the part of its own run, and of no other', () => {
    const entry = freshSession()
    entry.ensureLeg(CLIF_OPT_KEY)
    for (const key of [CLIF_KEY, CLIF_OPT_KEY])
      entry.programs.set(key, { listing: { functions: [], rows: [] }, level: 'as-built' })
    entry.programs.set(ASM_KEY, { kind: 'listing', listing: SAMPLE_MC, config: DEFAULT_ASM_CONFIG, executable: true })
    const page = driver(entry, { results: { results: noResults(), setProgram: () => {} } })
    const legs = { [TM_KEY]: 'tm', [CLIF_KEY]: 'as built', [CLIF_OPT_KEY]: 'optimized', [ASM_KEY]: 'asm' }
    page.replies.onReply({ kind: 'result', gen: 1, legs } as never)
    expect(storedLegs(page), 'precondition').toEqual(legs)

    page.replies.onReply({
      kind: 'clif-listing',
      key: CLIF_OPT_KEY,
      gen: 1,
      epoch: 0,
      listing: null,
      error: 'no listing',
    })
    expect(storedLegs(page)).toEqual({ [TM_KEY]: 'tm', [CLIF_KEY]: 'as built', [ASM_KEY]: 'asm' })
  })

  /** Several runs of a kind are on the page at once, and one of them has something to show later than the others. */
  it('a result keeps the part of a run whose entry stands and that it does not count', () => {
    const entry = freshSession()
    entry.ensureLeg(O2_RXM)
    entry.leg(DEFAULT_RXM_KEY).total = 84
    const given: LegKey[][] = []
    const page = driver(entry, {
      results: { results: noResults(), setProgram: () => {} },
      entries: (has) => {
        const keys = [DEFAULT_RXM_KEY, TM_KEY].filter(has)
        given.push(keys)
        return keys.map((key) => ({ key, flags: '' }))
      },
    })
    const first = { [DEFAULT_RXM_KEY]: 'as asked', [TM_KEY]: 'tm' }
    page.replies.onReply({ kind: 'result', gen: 1, legs: first, curried: false } as never)
    entry.dropLeg(DEFAULT_RXM_KEY)
    page.replies.onReply({ kind: 'result', gen: 1, legs: { [O2_RXM]: 'at -O2' }, curried: false } as never)
    expect(storedLegs(page)).toEqual({ ...first, [O2_RXM]: 'at -O2' })
    expect(page.program(), 'and where its compile stopped').toMatchObject({ rxmCompiled: { [DEFAULT_RXM_KEY]: 84 } })
    expect(given, 'asked of the runs either result counts').toEqual([[DEFAULT_RXM_KEY, TM_KEY]])
    page.replies.onReply({ kind: 'result', gen: 2, legs: { [O2_RXM]: 'at -O2' }, curried: false } as never)
    expect(storedLegs(page), 'none of the program before').toEqual({ [O2_RXM]: 'at -O2' })
  })

  it.each([
    ['clif', false],
    ['clif', true],
    ['asm', false],
    ['asm', true],
    ['llvm', false],
    ['llvm', true],
  ] as const)('a %s listing and its frames under another key leave the leg as it is, held: %s', (kind, isHeld) => {
    const [key, other] = STEPPERS[kind].keys
    const entry = freshSession()
    const leg = entry.leg<'clif'>(key)
    leg.gen = 1
    leg.hist.push(FACT_95, 1)
    leg.hist.push(FACT_95, 1)
    const program: ClifCompiled = { listing: { functions: [], rows: [] }, level: 'as-built' }
    entry.programs.set(key, program)
    if (isHeld) leg.hold = { rewinding: false }
    const hold = { ...leg.hold }
    const slot = new PaneSlot(kind, key)
    const panes = new PaneCollection()
    panes.add({
      id: `${kind}-0`,
      kind,
      slot,
      host: { isConnected: true } as unknown as HTMLElement,
      pane: { setProgram: () => {} } as never,
    } as never)
    const { replies, drawn } = driver(entry, { panes })

    replies.onReply({ ...STEPPERS[kind].listing, gen: 1, epoch: leg.epoch, key: other, error: null } as RunReply)
    replies.onReply({
      kind: 'frames',
      key: other,
      leg: kind,
      gen: 1,
      epoch: leg.epoch,
      frames: [STEPPERS[kind].frame],
      done: 'ended',
    } as RunReply)

    expect(entry.legs.get(key)).toBe(leg)
    expect({ length: leg.hist.length, done: leg.done }).toEqual({ length: 2, done: null })
    expect({ ...leg.hold }).toEqual(hold)
    expect(entry.programs.get(key)).toBe(program)
    expect(slot.key).toBe(key)
    expect([entry.legs.has(other), entry.programs.has(other)]).toEqual([false, false])
    expect(drawn()).toBe(0)
  })

  /** The value is the run's own, though the listing before it, which the stored result counts, ended with the same. */
  it.each(['clif', 'asm', 'llvm'] as const)(
    'marks the result at the end of a %s listing chosen once a `result` counts its run',
    (kind) => {
      const [from, to] = STEPPERS[kind].keys
      const entry = freshSession()
      // The page holds a leg under the chosen listing's key from when it asks for it, so the replies find it there.
      const leg = entry.leg<'clif'>(to)
      leg.gen = 1
      if (kind !== 'asm') leg.hold = { rewinding: false }
      const part = { value: { Value: { text: '42' } } } as never
      const counting = (...keys: string[]): ProgramResult => ({
        kind: 'result',
        gen: 1,
        legs: Object.fromEntries(keys.map((key) => [key, part])),
        curried: false,
        rxmCompiled: {},
      })
      const slot = new PaneSlot(kind, to)
      const panes = new PaneCollection()
      panes.add({
        id: `${kind}-0`,
        kind,
        slot,
        host: { isConnected: true } as unknown as HTMLElement,
        pane: { setProgram: () => {} } as never,
      } as never)
      const { replies } = driver(entry, { panes })

      replies.onReply({ ...STEPPERS[kind].listing, gen: 1, epoch: leg.epoch, key: to, error: null } as RunReply)
      replies.onReply({
        kind: 'frames',
        key: to,
        leg: kind,
        gen: 1,
        epoch: leg.epoch,
        frames: [STEPPERS[kind].frame],
        done: 'ended',
      } as RunReply)
      expect(leg.hist.length, 'precondition: the frame of the listing chosen').toBe(1)
      const marked = (r: ProgramResult) => resultMarked(r, slot.key, slot.resolve(entry), true)
      expect(marked(counting(from)), 'before it does').toBe(false)
      expect(marked(counting(from, to))).toBe(true)
    },
  )

  it('does not overwrite a distinct live rxm entry when compiled reports only the second key', () => {
    const entry = freshSession()
    const defaultRxm = entry.leg<'rxm'>(DEFAULT_RXM_KEY)
    const o1Key = 'rxm:3f'
    const o1Rxm = legState<RxmState>(true, 1_000_000)
    const defaultProg = { program: { instrs: [] } } as never
    const o1Prog = { program: { instrs: [{}] } } as never
    entry.legs.set(o1Key, o1Rxm)
    entry.programs.set(DEFAULT_RXM_KEY, defaultProg)
    entry.programs.set(o1Key, o1Prog)

    const rxmSlot = new PaneSlot('rxm', DEFAULT_RXM_KEY)
    const panes = new PaneCollection()
    panes.add({
      id: 'rxm-0',
      kind: 'rxm',
      slot: rxmSlot,
      host: { isConnected: true } as unknown as HTMLElement,
      pane: { setProgram: () => {} } as never,
    })
    const { replies } = driver(entry, { panes })

    const base = compiled(null, [])
    replies.onReply({
      ...base,
      gen: 2,
      statuses: {
        [LAMBDA_KEY]: base.statuses[LAMBDA_KEY] as never,
        [o1Key]: { available: true, reason: '', run: 'Running', cap: null, total_steps: 1 },
      },
      programs: {
        [o1Key]: o1Prog,
      },
      capped: { [o1Key]: false },
      first: { [o1Key]: null },
    })

    expect(entry.legs.get(DEFAULT_RXM_KEY)).toBe(defaultRxm)
    expect(entry.legs.get(o1Key)).toBe(o1Rxm)
    expect(entry.programs.get(o1Key)).toBe(o1Prog)
    expect(rxmSlot.key).toBe(DEFAULT_RXM_KEY)
  })
})

/** A leg ensured on demand: `leg-ready` starts its key over at step 0 and brings the owner column its clicks read. */
describe('a `leg-ready` reply', () => {
  const O1_RXM = 'rxm:3f'
  const O1_TM = 'tm:3f:unary:auto'
  const READY = {
    rxm: {
      kind: 'leg-ready',
      key: O1_RXM,
      leg: 'rxm',
      gen: 2,
      epoch: 1,
      status: { available: true, reason: '', run: 'Running', cap: null, total_steps: 55 },
      program: { program: FACT3 },
      capped: true,
      owner: Int32Array.of(-1, 99),
      first: frameOf({ pc: 17 }),
    },
    tm: {
      kind: 'leg-ready',
      key: O1_TM,
      leg: 'tm',
      gen: 2,
      epoch: 1,
      status: { available: true, reason: '', width: 8, run: null, total_steps: 55 },
      program: { program: ONE_RULE_PROGRAM, tapeNames: ['TAPE'] },
      capped: true,
      owner: Int32Array.of(-1, 99),
      first: tmFrame(0, 0, 'a'),
    },
  } as const satisfies Record<'rxm' | 'tm', RunReply>
  const LEG_KINDS = ['rxm', 'tm'] as const

  /**
   * A session holding `kind`'s leg at `epoch` with a finished run of generation 1 in its ring and an owner column
   * that bills instruction or state 0 to the construct. `seen` is what the page reads of that leg.
   */
  function ensured(kind: 'rxm' | 'tm', epoch: number) {
    const { key } = READY[kind]
    const entry = freshSession()
    const leg = entry.ensureLeg(key)
    leg.gen = 1
    leg.epoch = epoch
    leg.done = 'ended'
    for (const step of [7, 8]) leg.hist.push((kind === 'rxm' ? frameOf({ step }) : tmFrame(0, step, 'b')) as never, 1)
    const before = Int32Array.of(99, -1)
    const index = indexOfNode99({ [O1_TM]: before }, { [O1_RXM]: before })
    const { replies, drawn } = driver(entry, { index })
    const seen = () => ({
      frames: leg.hist.length,
      newest: leg.hist.newest,
      done: leg.done,
      gen: leg.gen,
      epoch: leg.epoch,
      status: leg.status,
      total: leg.total,
      totalCapped: leg.totalCapped,
      program: entry.programs.get(key) ?? null,
      owned: kind === 'rxm' ? index.instrsFor(key, 99) : index.statesFor(key, 99),
      drawn: drawn(),
    })
    return { replies, seen, leg }
  }

  /** `ensured`'s leg once `READY[kind]` is taken, with `over` in it. */
  const taken = (kind: 'rxm' | 'tm', over: { gen?: number; epoch?: number } = {}) => ({
    frames: 1,
    newest: READY[kind].first,
    done: null,
    gen: READY[kind].gen,
    epoch: READY[kind].epoch,
    status: { available: true, reason: '' },
    total: 55,
    totalCapped: true,
    program: READY[kind].program,
    owned: [1],
    drawn: 1,
    ...over,
  })

  it.each(LEG_KINDS)('starts the %s leg over at its step-0 frame, under its own program and owner column', (kind) => {
    const { replies, seen } = ensured(kind, 0)
    expect(seen(), 'precondition').toMatchObject({ frames: 2, done: 'ended', program: null, owned: [0], drawn: 0 })

    replies.onReply(READY[kind])
    expect(seen()).toEqual(taken(kind))
  })

  /** The seed gives a pin back once it has told a view its program, which drops the pin's rows. */
  it.each([
    ['rxm', READY.rxm],
    ['tm', READY.tm],
  ] as const)(
    'leaves an %s view on the run to the seed of the draw after it, and one on another run alone',
    (kind, reply) => {
      const entry = freshSession()
      entry.ensureLeg(reply.key)
      const panes = new PaneCollection()
      const unseen: UnseenViews = new WeakSet()
      const views = [reply.key, keyOf(kind)].map((key, i) => {
        const pane = { setProgram: () => {} } as never
        const slot = new PaneSlot(kind as 'rxm', key)
        panes.add({ id: `pane-${i}`, kind: kind as 'rxm', slot, host: { isConnected: true } as HTMLElement, pane })
        return pane
      })
      driver(entry, { panes, unseen }).replies.onReply(reply)
      expect(views.map((pane) => unseen.has(pane))).toEqual([true, false])
    },
  )

  it.each(LEG_KINDS)("gives the %s leg's ring the budget the leg was asked for with", (kind) => {
    const { replies, leg } = ensured(kind, 0)
    leg.budget = 1
    replies.onReply(READY[kind])
    leg.hist.follow(true)
    leg.hist.push(READY[kind].first as never, 1)
    expect(leg.hist.evicted, 'the step-0 frame, larger than the budget, once there is a newer one').toBe(true)
  })

  it.each(LEG_KINDS)("is dropped for the %s leg when it answers an epoch before the leg's own", (kind) => {
    const { replies, seen } = ensured(kind, 2)
    const before = seen()

    replies.onReply(READY[kind])
    expect(seen(), 'epoch 1 at a leg of epoch 2').toEqual(before)

    replies.onReply({ ...READY[kind], epoch: 2 })
    expect(seen(), "the leg's own epoch").toEqual(taken(kind, { epoch: 2 }))
  })

  it.each(LEG_KINDS)('is dropped for the %s leg when it answers a generation before the live one', (kind) => {
    const { replies, seen } = ensured(kind, 0)
    const port = fakePort()
    const client = new SessionClient(port, (r) => replies.onReply(r), noRepaint)
    client.supersede()
    const live = client.supersede()
    const before = seen()

    port.deliver({ ...READY[kind], gen: live - 1 })
    expect(seen(), 'the generation before').toEqual(before)

    port.deliver({ ...READY[kind], gen: live })
    expect(seen(), 'the live generation').toEqual(taken(kind, { gen: live }))
  })
})

/** A view under flags the program's index has no rxm column for: the reply that brings its rows brings the column. */
describe('the rxm owner column a listing brings', () => {
  const MC = { target: 'arm64', functions: [], rows: [] } as never
  const rxmOwner = Int32Array.of(-1, 99)

  it.each<RunReply>([
    { kind: 'llvm-listing', key: 'llvm:1f', gen: 1, epoch: 0, program: LLVM_PROGRAM, error: null, rxmOwner },
    {
      kind: 'llvm-listing',
      key: 'llvm:1f',
      gen: 1,
      epoch: 0,
      program: null,
      error: 'refused',
      trapped: null,
      rxmOwner,
    },
    {
      kind: 'clif-listing',
      key: 'clif:1f:none',
      gen: 1,
      epoch: 0,
      listing: { functions: [], rows: [] },
      level: 'as-built',
      error: null,
      rxmOwner,
    },
    {
      kind: 'asm-listing',
      key: 'asm:1f:none:arm64',
      gen: 1,
      epoch: 0,
      listing: MC,
      config: { emitter: 'clif', target: 'arm64', listing: 'as-built' },
      executable: false,
      error: null,
      rxmOwner,
    },
    // One the run has no listing for, which leaves what the run owns known.
    {
      kind: 'clif-listing',
      key: 'clif:1f:none',
      gen: 1,
      epoch: 0,
      listing: null,
      error: 'refused',
      rxmOwner,
    },
    {
      kind: 'asm-listing',
      key: 'asm:1f:none:arm64',
      gen: 1,
      epoch: 0,
      listing: null,
      config: { emitter: 'clif', target: 'arm64', listing: 'as-built' },
      executable: false,
      error: 'refused',
      rxmOwner,
    },
  ])('goes into the index under its rxm key, from $kind with the error $error', (reply) => {
    const index = indexOfNode99({}, { [DEFAULT_RXM_KEY]: Int32Array.of(99) })
    const entry = freshSession()
    if ('key' in reply) entry.ensureLeg(reply.key)
    const { replies } = driver(entry, { index })

    replies.onReply(reply)
    expect(index.instrsFor('rxm:1f', 99)).toEqual([1])
    expect(index.instrsFor(DEFAULT_RXM_KEY, 99), "the default program's own").toEqual([0])
  })
})
