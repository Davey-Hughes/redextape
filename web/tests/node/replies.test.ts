import type { EditorView } from '@codemirror/view'
import { describe, expect, it, vi } from 'vitest'
import type { AsmState } from '../../src/asm-view'
import { createDraw } from '../../src/draw'
import { createHeadReporter, type HeadOf } from '../../src/head-report'
import { LambdaTrees } from '../../src/lambda-trees'
import { LEGS } from '../../src/legs'
import { LinkIndex } from '../../src/link'
import type { LinkWiring } from '../../src/link-wiring'
import { LlvmIr } from '../../src/llvm-ir'
import type { LlvmShown } from '../../src/llvm-view'
import { PaneCollection } from '../../src/panes'
import { createPlayer } from '../../src/player'
import type { FramesReply, RecordEnd, RunReply } from '../../src/protocol'
import {
  ASM_ABSENT,
  CLIF_ABSENT,
  clifFrameBytes,
  lambdaFrameBytes,
  rxmFrameBytes,
  tmFrameBytes,
} from '../../src/protocol'
import { type ProgramResult, programRows } from '../../src/readout'
import { createReplies, type UnseenViews } from '../../src/replies'
import { SessionClient } from '../../src/session-client'
import type { ClifHold, LegState, Session } from '../../src/sessions'
import { holdAsmLeg, holdClifLeg, legControlState, PaneSlot, rewindLeg } from '../../src/sessions'
import { LinkPositions } from '../../src/share-positions'
import type {
  ClifListing,
  ClifState,
  LambdaState,
  LlvmListing,
  RxmProgram,
  RxmState,
  RxmStatus,
  TmProgram,
  TmState,
} from '../../src/types'
import { FACT_95 } from './clif-frames'
import { clock } from './frame-clock'
import { legState } from './leg-fixture'
import { frameOf } from './rxm-fixtures'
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

/** The program's session with every leg and nothing compiled yet, exactly as `main.ts` builds it. */
function freshSession(): Session {
  return {
    client: fakeClient(),
    legs: {
      lambda: legState<LambdaState>(false, 1_000_000),
      rxm: legState<RxmState>(false, 1_000_000),
      tm: legState<TmState>(false, 1_000_000),
      clif: legState<ClifState>(false, 1_000_000),
      asm: legState<AsmState>(false, 1_000_000),
    },
    programs: { rxm: null, tm: null, clif: null, asm: null },
  }
}

const compiled = (tmProgram: TmProgram | null, tapeNames: string[]): Extract<RunReply, { kind: 'compiled' }> => ({
  kind: 'compiled',
  gen: 1,
  statuses: {
    lambda: { available: true, reason: '', node: null, run: null },
    rxm: { available: false, reason: 'no rxm leg', run: null, cap: null, total_steps: null },
    tm: { available: true, reason: '', width: 8, run: null, total_steps: null },
    clif: { available: false, reason: '', run: null, cap: null, total_steps: null },
    asm: { available: false, reason: '', run: null, cap: null, total_steps: null },
  },
  programs: {
    rxm: null,
    tm: tmProgram === null ? null : { program: tmProgram, tapeNames },
    clif: null,
    asm: null,
  },
  capped: { tm: false, rxm: false },
  declinedSpan: null,
  linkIndex: null,
  first: { lambda: null, rxm: null, tm: null, clif: null, asm: null },
  lambdaTree: null,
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
    panes?: PaneCollection
    unseen?: UnseenViews
    /** For the `result` arm alone, which writes `results` and stores what `setProgram` takes. */
    results?: { readonly results: HTMLElement; readonly setProgram: (r: ProgramResult) => void }
  } = {},
) {
  const dispatched: unknown[] = []
  const indexed: unknown[] = []
  let drawn = 0
  const view = { dispatch: (t: unknown) => dispatched.push(t) } as unknown as EditorView
  const links = { setIndex: (i: unknown) => indexed.push(i) } as unknown as LinkWiring
  const replies = createReplies({
    setProgram: opts.results?.setProgram ?? (() => undefined),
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
  })
  return { replies, dispatched, indexed, drawn: () => drawn }
}

describe('a session retains its last compiled machine', () => {
  /**
   * THE RETENTION ITSELF. `tapeNames` is retained beside the program rather than derived from it —
   * `TmProgram` carries `tapes: 1` and no names at all, so a pane seeded from the program alone would
   * label its tapes by index while every pane seeded from a reply labelled them properly.
   */
  it('holds the program and the tape names a `compiled` reply carried', () => {
    const entry = freshSession()
    const { replies, dispatched, indexed, drawn } = driver(entry)

    expect(entry.programs.tm).toBeNull()
    replies.onReply(compiled(ONE_RULE_PROGRAM, ['TAPE', 'STACK']))

    expect(entry.programs.tm?.program).toBe(ONE_RULE_PROGRAM)
    expect(entry.programs.tm?.tapeNames).toEqual(['TAPE', 'STACK'])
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
    expect(entry.programs.tm).not.toBeNull()

    replies.onReply(compiled(null, []))

    expect(entry.programs.tm).toBeNull()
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

    expect(entry.programs.tm?.program).toBe(second)
    expect(entry.programs.tm?.tapeNames).toEqual(['REG'])
  })
})

/**
 * **A `clif-listing` WITH NO LISTING SAYS THE CLIF LEG HAS NO STEPPER**, so the page takes the leg's part out of the
 * result it stored: a stepper that throws is dropped with no `result` after it to say so.
 */
describe('a `clif-listing` reply with no listing', () => {
  /** The reply `session-worker.ts`'s `clifThrew` posts for a stepper that threw, at the leg's epoch. */
  const THREW: RunReply = { kind: 'clif-listing', gen: 1, epoch: 0, listing: null, error: 'the stepper threw' }

  it("tells the page the CLIF leg has no stepper, at the leg's epoch alone, and draws", () => {
    const entry = freshSession()
    let absent = 0
    const clif = {
      loaded: () => undefined,
      settled: () => undefined,
      absent: () => {
        absent += 1
      },
    }
    const { replies, drawn } = driver(entry, { clif })

    replies.onReply({
      kind: 'clif-listing',
      gen: 1,
      epoch: 0,
      listing: { functions: [], rows: [] },
      level: 'as-built',
      error: null,
    })
    expect(absent, 'a listing').toBe(0)
    replies.onReply({ kind: 'clif-listing', gen: 1, epoch: 1, listing: null, error: 'the stepper threw' })
    expect(absent, "another epoch's").toBe(0)
    expect(drawn()).toBe(1)

    replies.onReply(THREW)
    expect(absent, "none, at the leg's epoch").toBe(1)
    expect(entry.legs.clif?.status).toEqual({ available: false, reason: 'the stepper threw' })
    expect(drawn()).toBe(2)
  })

  it("ends the CLIF leg's ⏭ run and its following", () => {
    const entry = freshSession()
    const { replies } = driver(entry)
    const leg = entry.legs.clif as LegState<ClifState>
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
      legOf: (l) => entry.legs[l] as LegState<unknown>,
      run,
      awaitingRun: () => false,
      short: () => undefined,
      draw: () => undefined,
    })
    const hear = (reply: RunReply) => {
      replies.onReply(reply)
      positions.onReply(reply)
    }
    positions.hold(1, { lambda: 50 })
    hear(compiled(ONE_RULE_PROGRAM, ['TAPE']))
    // A `⏭` ON THE CLIF VIEW, RUNNING WHEN THE RUN'S FIRST `result` COMES, so the link's position waits for it.
    const clif = entry.legs.clif as LegState<ClifState>
    clif.running = true
    positions.onReply({ kind: 'result', gen: 1 } as unknown as RunReply)
    expect(run.mock.calls, 'precondition: no run while the CLIF leg runs').toEqual([])

    hear(THREW)
    expect(run.mock.calls).toEqual([['lambda', 50]])
  })

  it("stops the CLIF leg's play", () => {
    const entry = freshSession()
    const { replies } = driver(entry)
    const leg = entry.legs.clif as LegState<ClifState>
    leg.hist.push(FACT_95, 1)
    leg.hist.push(FACT_95, 1)
    leg.playing = true

    replies.onReply(THREW)
    expect(leg.playing).toBe(false)
  })

  it('stops the player waking for the CLIF leg after its next frame', () => {
    const entry = freshSession()
    const { replies } = driver(entry)
    const leg = entry.legs.clif as LegState<ClifState>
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

  /**
   * **THE WHOLE PATH: A THROW, THEN A LISTING CHOSEN, IN ONE GENERATION.** `popHeld` stops play itself on a switch to
   * another generation's frames, so the leg's frames are generation 1's, the listing's own: at 0 the switch would stop
   * play whatever the throw did.
   */
  it("plays none of a later listing's frames unprompted", () => {
    const entry = freshSession()
    const { replies } = driver(entry)
    const leg = entry.legs.clif as LegState<ClifState>
    leg.gen = 1
    leg.hist.push(FACT_95, 1)
    leg.hist.push(FACT_95, 1)
    const c = clock()
    const player = createPlayer({ speed: () => 1000, draw: () => undefined, frame: c.frame })
    player.toggle(leg)
    c.run(0)

    replies.onReply(THREW)
    // A LISTING CHOSEN, AS `main.ts`'s `clifSync` POSTS ONE: the leg held, then the listing and its first chunks.
    holdClifLeg(leg, undefined)
    replies.onReply({
      kind: 'clif-listing',
      gen: 1,
      epoch: leg.epoch,
      listing: { functions: [], rows: [] },
      level: 'optimised',
      error: null,
    })
    for (let i = 0; i < 2; i++) {
      replies.onReply({ kind: 'frames', leg: 'clif', gen: 1, epoch: leg.epoch, frames: [FACT_95], done: null })
    }
    expect(leg.hist.length, "precondition: the new listing's two frames").toBe(2)
    c.run(16)
    c.run(32)
    expect(leg.hist.head).toBe(0)
    expect(leg.playing).toBe(false)
  })
})

/**
 * **A CLIF LEG HELD FOR A LISTING CHOSEN CHANGES IN ONE DRAW** (`ClifHold`): its ring, end and listing stay as they
 * are until the first chunk of the hold's epoch, which comes with the listing that came for it, and the readout keeps
 * the CLIF part it held. The leg holds two frames of `fact.rxt`'s step 95, so a ring emptied for the new chunk's one
 * frame is told from one it was pushed onto.
 */
describe('a CLIF leg held for a listing chosen', () => {
  /** The listing the leg shows when the hold begins, and the one the hold's `clif-listing` brings. */
  const LEFT: ClifListing = { functions: [], rows: [] }
  const CHOSEN: ClifListing = { functions: [], rows: [] }
  /** The listing `entry` holds as its CLIF program, told by identity: the two above are equal in value. */
  const shown = (entry: Session) => {
    const p = entry.programs.clif
    return p !== null && 'listing' in p ? p.listing : null
  }

  function held(part?: ClifHold['part']) {
    const entry = freshSession()
    const clif = legState<ClifState>(true, 1_000_000)
    for (let i = 0; i < 2; i++) clif.hist.push(FACT_95, clifFrameBytes(FACT_95))
    clif.done = 'ended'
    clif.gen = 1
    const withClif: Session = {
      ...entry,
      legs: { ...entry.legs, clif },
      programs: { ...entry.programs, clif: { listing: LEFT, level: 'as-built' } },
    }
    holdClifLeg(clif, part)
    return { entry: withClif, clif }
  }
  const listing = (epoch: number, gen = 1): RunReply => ({
    kind: 'clif-listing',
    gen,
    epoch,
    listing: CHOSEN,
    level: 'optimised',
    error: null,
  })
  const chunk = (epoch: number, gen = 1): RunReply => ({
    kind: 'frames',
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
    expect(shown(entry), 'the listing the hold keeps, until the chunk').toBe(LEFT)
    expect(clif.hist.length, 'the frames the hold keeps').toBe(2)
    expect(clif.done, 'the end the hold keeps').toBe('ended')
    expect(drawn, 'no draw for the listing alone').toBe(0)
    clif.playing = true
    replies.onReply(chunk(clif.epoch))
    expect(shown(entry), 'the listing chosen, with its chunk').toBe(CHOSEN)
    expect(clif.hist.length, "the chunk's frame alone").toBe(1)
    expect(clif.clifHold).toBeUndefined()
    expect(clif.playing, 'same-generation listing switch keeps playing').toBe(true)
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
    expect(clif.clifHold).toBeUndefined()
  })

  it('drops a first chunk no listing came for, and stays held', () => {
    const { entry, clif } = held()
    const { replies } = driver(entry)
    replies.onReply(chunk(clif.epoch))
    replies.onReply(listing(clif.epoch, 1))
    replies.onReply(chunk(clif.epoch, 2))
    expect(shown(entry), 'the listing the hold keeps').toBe(LEFT)
    expect(clif.hist.length, 'the frames the hold keeps, none pushed').toBe(2)
    expect(clif.done).toBe('ended')
    expect(clif.clifHold, 'still held').toBeDefined()
  })

  /** A client at generation 1 whose compile has answered, as the hold's generation is. */
  const answered = (port: ReturnType<typeof fakePort>, client: SessionClient): void => {
    port.deliver({ kind: 'frames', leg: 'clif', gen: client.supersede(), epoch: 0, frames: [], done: null })
  }

  /** Plan call P1's case: the `run` is the page's to post, at the leg's new epoch, and the ring follows it. */
  it("the hold's end posts a waiting ⏭'s run", () => {
    const { entry, clif } = held()
    const port = fakePort()
    const client = new SessionClient(port, () => undefined, noRepaint)
    answered(port, client)
    clif.runAfterHold = true
    const { replies } = driver({ ...entry, client })
    replies.onReply(listing(clif.epoch))
    expect(port.sent, 'nothing before the first chunk').toEqual([])
    replies.onReply(chunk(clif.epoch))
    replies.onReply(chunk(clif.epoch))
    expect(port.sent).toEqual([{ kind: 'run', gen: 1, leg: 'clif', epoch: clif.epoch, to: null }])
    expect({ running: clif.running, after: clif.runAfterHold, head: clif.hist.head }).toEqual({
      running: true,
      after: undefined,
      head: 1,
    })
  })

  /** As `toNewest` does, it posts no `run` of frames the worker no longer holds: a compile claimed since. */
  it("the hold's end during a compile drops a waiting ⏭'s run and posts nothing", () => {
    const { entry, clif } = held()
    const port = fakePort()
    const client = new SessionClient(port, () => undefined, noRepaint)
    answered(port, client)
    client.supersede()
    clif.runAfterHold = true
    const { replies } = driver({ ...entry, client })
    replies.onReply(listing(clif.epoch))
    replies.onReply(chunk(clif.epoch))
    expect({ sent: port.sent, running: clif.running, after: clif.runAfterHold }).toEqual({
      sent: [],
      running: false,
      after: undefined,
    })
  })

  /** **A REASON ENDS THE HOLD WITH NO FRAMES TO WAIT FOR**, so a `⏭` waiting on it has no recording to run. */
  it("a reason in place of the listing ends the hold and drops a waiting ⏭'s run", () => {
    const { entry, clif } = held()
    clif.runAfterHold = true
    const { replies } = driver(entry)
    replies.onReply({ kind: 'clif-listing', gen: 1, epoch: clif.epoch, listing: null, error: 'threw' })
    expect({ hold: clif.clifHold, after: clif.runAfterHold, length: clif.hist.length }).toEqual({
      hold: undefined,
      after: undefined,
      length: 0,
    })
  })

  it('lets go of the listing it kept at a compile and at a rewind', () => {
    for (const end of ['compiled', 'rewind'] as const) {
      const { entry, clif } = held()
      const { replies } = driver(entry)
      replies.onReply(listing(clif.epoch))
      expect(clif.clifHold?.landing?.compiled, `precondition: the listing is kept on the leg (${end})`).toEqual({
        listing: CHOSEN,
        level: 'optimised',
      })
      if (end === 'compiled') replies.onReply(compiled(null, []))
      else rewindLeg(clif)
      expect(clif.clifHold, end).toBeUndefined()
    }
  })

  it("keeps the CLIF part it held in a result of its generation, and not in one of another's", () => {
    const part = { held: 'the CLIF part at the press' } as never
    const { entry } = held({ gen: 1, clif: part })
    const stored: ProgramResult[] = []
    const { replies } = driver(entry, {
      results: { results: { dataset: {} } as HTMLElement, setProgram: (r) => stored.push(r) },
    })
    const result = (gen: number): RunReply =>
      ({
        kind: 'result',
        gen,
        legs: { lambda: 'λ', rxm: 'rxm', tm: 'tm', clif: CLIF_ABSENT, asm: ASM_ABSENT },
        pinned: false,
      }) as never
    replies.onReply(result(1))
    replies.onReply(result(2))
    const clifOf = (r: ProgramResult | undefined) => (r?.kind === 'result' ? r.legs.clif : 'no result')
    expect(clifOf(stored[0]), 'its generation').toBe(part)
    expect(clifOf(stored[1]), "another generation's").toBe(CLIF_ABSENT)
    expect(stored[0]?.kind === 'result' && stored[0].legs.tm, 'the other legs, as they came').toBe('tm')
  })
})

it("a `result` is stored with the reply's own word on a pinned width and a curried lowering", () => {
  for (const said of [
    { pinned: true, curried: false },
    { pinned: false, curried: true },
  ]) {
    const stored: ProgramResult[] = []
    const { replies } = driver(freshSession(), {
      results: { results: { dataset: {} } as HTMLElement, setProgram: (r) => stored.push(r) },
    })
    replies.onReply({ kind: 'result', gen: 1, legs: {}, ...said } as never)
    expect(stored).toEqual([expect.objectContaining(said)])
  }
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
    const rxm = entry.legs.rxm as LegState<RxmState>
    rxm.total = compiled
    const status: RxmStatus = { available: true, reason: '', run: 'Running', cap: null, total_steps: total }
    const legs = {
      lambda: { status: { ...declined, node: null }, state: null, value: null, declinedSpan: null },
      rxm: { status, value: 'Unfinished' },
      tm: { status: { ...declined, width: null, total_steps: null }, value: null },
      clif: CLIF_ABSENT,
      asm: ASM_ABSENT,
    }
    replies.onReply({ kind: 'result', gen: 1, legs, pinned: false } as never)
    return programRows(stored.at(-1) ?? null).find((r) => r.label === 'rxm steps')?.value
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
          lambda: entry.legs.lambda?.hist.current,
          rxm: entry.legs.rxm?.hist.length,
          tm: entry.legs.tm?.hist.current,
          gens: [entry.legs.lambda?.gen, entry.legs.tm?.gen],
          tree: trees.want(0),
          build: trees.buildOf(),
        }),
    })
    const tree = wireOf('(λx. x) (λy. y)')
    const [lambda, tm] = [lambdaFrame('(λx. x) (λy. y)'), tmFrame(0, 0, '#')]

    replies.onReply({
      ...compiled(ONE_RULE_PROGRAM, ['TAPE']),
      first: { lambda, rxm: null, tm, clif: null, asm: null },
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
        return { reply: { kind: 'frames', leg: 'lambda', gen: 1, epoch, frames, done }, frames }
      }
      case 'tm': {
        const frames = steps.map((step) => tmFrame(0, step, 'a'))
        return { reply: { kind: 'frames', leg: 'tm', gen: 1, epoch, frames, done }, frames }
      }
      case 'rxm': {
        const frames = steps.map((step) => frameOf({ step }))
        return { reply: { kind: 'frames', leg: 'rxm', gen: 1, epoch, frames, done }, frames }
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
      leg: () => entry.legs[leg] as LegState<unknown>,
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
    if (!inChunk) h.send({ kind: 'frames', leg: 'rxm', gen: 1, epoch: 0, frames: [], done: 'ended', endFrame: end })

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
    ({ kind: 'frames', leg, gen: 1, epoch: 0, frames: [...frames], done }) as RunReply
  const ringOf = (entry: Session, leg: Ended): LegState<{ readonly next: unknown }> =>
    entry.legs[leg] as LegState<{ readonly next: unknown }>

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
    leg: 'tm',
    gen: 1,
    epoch: 0,
    frames: [from, from + 1].map((step) => tmFrame(0, step, 'a')),
    done,
  })
  /** The TM leg running and following, as `⏭`'s press leaves it, and the switch over it. */
  const running = () => {
    const entry = freshSession()
    const tm = entry.legs.tm as LegState<TmState>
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
    entry.legs.lambda = lambda
    // **FOLLOWING WITH NO RUN**, so that what reports is the oldest step alone, not the run's reply.
    lambda.hist.follow(true)
    const sent: Omit<HeadOf, 'held'>[] = []
    const reporter = createHeadReporter({ post: (h) => sent.push(h), frame: q.frame })
    const d = driver(entry, { frame: q.frame, heads: { now: reporter.now } })
    const chunk = (from: number): RunReply => ({
      kind: 'frames',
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
      { leg: 'lambda', epoch: 0, step: 3, playing: false, shown: false, oldest: 1 },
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
    entry.legs.lambda = lambda
    lambda.running = true
    lambda.hist.follow(true)
    const sent: Omit<HeadOf, 'held'>[] = []
    const reporter = createHeadReporter({ post: (h) => sent.push(h), frame: q.frame })
    const d = driver(entry, { frame: q.frame, heads: { now: reporter.now } })
    const chunk = (from: number): RunReply => ({
      kind: 'frames',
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
      { leg: 'lambda', epoch: 0, step: 1, playing: false, shown: false, oldest: 0 },
      { leg: 'lambda', epoch: 0, step: 3, playing: false, shown: false, oldest: 0 },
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
      statuses: { ...base.statuses, rxm },
      programs: { ...base.programs, rxm: { program: LISTING } },
    })
    expect(entry.programs.rxm).toEqual({ program: LISTING })

    replies.onReply(compiled(ONE_RULE_PROGRAM, ['TAPE']))
    expect(entry.programs.rxm).toBeNull()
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
        rxm: { available: true, reason: '', run: 'Running', cap: null, total_steps: 1_000_008 },
        tm: { ...base.statuses.tm, total_steps: 5_000_000 },
        clif: { ...base.statuses.clif, total_steps: 77 },
        asm: { ...base.statuses.asm, total_steps: 99 },
      },
      capped: { tm: true, rxm: false },
    })

    const kept = Object.fromEntries(
      LEGS.map((leg) => [leg, { total: entry.legs[leg]?.total, totalCapped: entry.legs[leg]?.totalCapped }]),
    )
    expect(kept).toEqual({
      lambda: { total: null, totalCapped: false },
      rxm: { total: 1_000_008, totalCapped: false },
      tm: { total: 5_000_000, totalCapped: true },
      clif: { total: null, totalCapped: false },
      asm: { total: null, totalCapped: false },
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

  it('forwards asm-load, updates asm-listing state, and calls absent() on arm64/error', () => {
    const entry = freshSession()
    const loaded: unknown[] = []
    let absentCalls = 0
    const { replies, drawn } = driver(entry, {
      asm: {
        loaded: (target, state, error) => loaded.push({ target, state, error }),
        settled: () => {},
        absent: () => {
          absentCalls += 1
        },
        target: () => 'x86-64',
      },
    })
    replies.onReply({ kind: 'asm-load', target: 'x86-64', state: 'ready' })
    expect(loaded).toEqual([{ target: 'x86-64', state: 'ready', error: null }])
    expect(drawn()).toBe(1)

    replies.onReply({
      kind: 'asm-listing',
      gen: 1,
      epoch: 0,
      listing: SAMPLE_MC,
      config: ARM64_CFG,
      executable: false,
      error: null,
    })
    expect(entry.programs.asm).toEqual({
      kind: 'listing',
      listing: SAMPLE_MC,
      config: ARM64_CFG,
      executable: false,
    })
    expect(entry.legs.asm?.status).toEqual({ available: false, reason: '' })
    expect(absentCalls).toBe(1)

    replies.onReply({
      kind: 'asm-listing',
      gen: 1,
      epoch: 0,
      listing: null,
      config: X86_CFG,
      executable: false,
      error: 'step failed',
    })
    expect(entry.programs.asm).toEqual({ kind: 'error', error: 'step failed', config: X86_CFG })
    expect(entry.legs.asm?.status).toEqual({ available: false, reason: 'step failed' })
    expect(absentCalls).toBe(2)
    expect(drawn()).toBe(3)
  })

  it('holds x86-64 asm frames and readout part across listing switches until the new chunk lands', () => {
    const entry = freshSession()
    const asm = legState<typeof SAMPLE_ASM_FRAME>(true, 1_000_000)
    asm.hist.push(SAMPLE_ASM_FRAME, 256)
    asm.gen = 1
    const part = { held: 'asm readout' } as never
    const stored: ProgramResult[] = []
    const withAsm: Session = { ...entry, legs: { ...entry.legs, asm } }
    holdAsmLeg(asm, { gen: 1, asm: part })

    const { replies, drawn } = driver(withAsm, {
      results: { results: { dataset: {} } as HTMLElement, setProgram: (r) => stored.push(r) },
      asm: {
        loaded: () => {},
        settled: () => {},
        absent: () => {},
        target: () => 'x86-64',
      },
    })

    replies.onReply({
      kind: 'asm-listing',
      gen: 1,
      epoch: asm.epoch,
      listing: SAMPLE_MC,
      config: { ...X86_CFG, listing: 'optimised' },
      executable: true,
      error: null,
    })
    expect(asm.asmHold?.landing?.compiled.kind).toBe('listing')
    expect(drawn()).toBe(0)

    replies.onReply({
      kind: 'result',
      gen: 1,
      legs: { lambda: 'λ', rxm: 'rxm', tm: 'tm', clif: CLIF_ABSENT, asm: ASM_ABSENT },
      pinned: false,
    } as never)
    expect(stored[0]?.kind === 'result' && stored[0].legs.asm).toBe(part)

    replies.onReply({
      kind: 'frames',
      leg: 'asm',
      gen: 1,
      epoch: asm.epoch,
      frames: [SAMPLE_ASM_FRAME],
      done: null,
    })
    expect(asm.asmHold).toBeUndefined()
    expect(withAsm.programs.asm?.kind).toBe('listing')
    expect(asm.hist.length).toBe(1)
  })

  it('drops hold, clears stale programs.asm and open panes, and calls absent() when active asm-load fails', () => {
    const entry = freshSession()
    const asm = legState<typeof SAMPLE_ASM_FRAME>(true, 1_000_000)
    asm.hist.push(SAMPLE_ASM_FRAME, 256)
    const staleProgram = { kind: 'listing', listing: SAMPLE_MC, config: X86_CFG, executable: true } as const
    const withAsm: Session = {
      ...entry,
      legs: { ...entry.legs, asm },
      programs: { ...entry.programs, asm: staleProgram },
    }
    holdAsmLeg(asm, { gen: 1, asm: { held: 'asm readout' } as never })
    let absentCalls = 0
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
        setLoad: (state: string, error: string | null) => paneCalls.push(['load', state, error]),
      } as never,
    })

    const { replies } = driver(withAsm, {
      panes,
      asm: {
        loaded: () => {},
        settled: () => {},
        absent: () => {
          absentCalls += 1
        },
        target: () => 'x86-64',
      },
    })

    // Failure for another hovered target leaves active x86-64 hold, listing, and readout intact.
    replies.onReply({ kind: 'asm-load', target: 'arm64', state: 'failed', error: 'no arm64' })
    expect(asm.asmHold).toBeDefined()
    expect(asm.hist.length).toBe(1)
    expect(withAsm.programs.asm).toEqual(staleProgram)
    expect(absentCalls).toBe(0)
    expect(paneCalls).toEqual([])

    replies.onReply({ kind: 'asm-load', target: 'x86-64', state: 'failed', error: 'offline' })
    expect(asm.asmHold).toBeUndefined()
    expect(asm.hist.length).toBe(0)
    expect(asm.status).toEqual({ available: false, reason: '' })
    expect(withAsm.programs.asm).toBeNull()
    expect(absentCalls).toBe(1)
    expect(paneCalls).toEqual([
      ['program', null],
      ['load', 'failed', 'offline'],
    ])

    // Also clears stale programs.asm and open panes when no asmHold was active.
    withAsm.programs.asm = staleProgram
    paneCalls.length = 0
    replies.onReply({ kind: 'asm-load', target: 'x86-64', state: 'failed', error: 'retry failed' })
    expect(withAsm.programs.asm).toBeNull()
    expect(absentCalls).toBe(2)
    expect(paneCalls).toEqual([
      ['program', null],
      ['load', 'failed', 'retry failed'],
    ])
  })

  /** The asm leg holding one frame, played, beside the listing it plays: what each arm below takes the stepper from. */
  function playingAsm() {
    const entry = freshSession()
    const asm = legState<typeof SAMPLE_ASM_FRAME>(true, 1_000_000)
    asm.hist.push(SAMPLE_ASM_FRAME, 256)
    asm.playing = true
    const program = { kind: 'listing', listing: SAMPLE_MC, config: X86_CFG, executable: true } as const
    const withAsm: Session = {
      ...entry,
      legs: { ...entry.legs, asm },
      programs: { ...entry.programs, asm: program },
    }
    const { replies } = driver(withAsm, {
      asm: { loaded: () => {}, settled: () => {}, absent: () => {}, target: () => 'x86-64' },
    })
    return { asm, replies }
  }

  it("stops the asm leg's play when its stepper throws", () => {
    const { asm, replies } = playingAsm()
    // `session-worker.ts`'s `asmThrew`.
    replies.onReply({
      kind: 'asm-listing',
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
   * **NO PLAYING LEG IS KNOWN TO MEET THIS FAILURE**: the worker keeps a package it has loaded, and a switch of target
   * stops play as it rewinds the leg. The case holds the arm to the rule the other two follow, should one ever meet it.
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
    setLoad: () => {},
  })

  it('holds clif listing and frames across compiled and swaps atomically on first frames(clif)', () => {
    const entry = freshSession()
    const clif = entry.legs.clif as LegState<ClifState>
    clif.status = { available: true, reason: '' }
    clif.gen = 1
    clif.epoch = 2
    clif.playing = true
    clif.running = true
    clif.runAfterHold = true
    clif.done = 'ended'
    clif.hist.push(FACT_95, clifFrameBytes(FACT_95))
    clif.hist.push(FACT_95, clifFrameBytes(FACT_95))
    entry.programs.clif = { listing: OLD_CLIF, level: 'as-built' }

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
        rxm: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        clif: { available: true, reason: '', run: null, cap: null, total_steps: null },
      },
    })

    expect(entry.programs.clif).toEqual({ listing: OLD_CLIF, level: 'as-built' })
    expect(paneCalls).toEqual([])
    expect(clif.hist.length).toBe(2)
    expect(clif.done).toBe('ended')
    expect(clif.status).toEqual({ available: true, reason: '' })
    expect(clif.epoch).toBe(0)
    expect(clif.playing).toBe(false)
    expect(clif.running).toBe(false)
    expect(clif.runAfterHold).toBeUndefined()
    expect(clif.gen).toBe(1)
    expect(clif.clifHold).toEqual({ rewinding: false })
    expect(drawn()).toBe(1)

    // New-generation result while held must not leak previous generation's clif part.
    replies.onReply({
      kind: 'result',
      gen: 2,
      legs: { lambda: 'λ', rxm: 'rxm', tm: 'tm', clif: CLIF_ABSENT, asm: ASM_ABSENT },
      pinned: false,
    } as never)
    expect(stored[0]?.kind === 'result' && stored[0].legs.clif).toBe(CLIF_ABSENT)

    replies.onReply({
      kind: 'clif-listing',
      gen: 2,
      epoch: 0,
      listing: NEW_CLIF,
      level: 'as-built',
      error: null,
    })
    expect(entry.programs.clif).toEqual({ listing: OLD_CLIF, level: 'as-built' })
    expect(clif.clifHold?.landing).toEqual({
      gen: 2,
      epoch: 0,
      compiled: { listing: NEW_CLIF, level: 'as-built' },
    })
    expect(drawn()).toBe(2)

    clif.playing = true
    const replacement = { ...FACT_95, step: 1 }
    replies.onReply({
      kind: 'frames',
      leg: 'clif',
      gen: 2,
      epoch: 0,
      frames: [replacement],
      done: null,
    })
    expect(clif.clifHold).toBeUndefined()
    expect(clif.playing).toBe(false)
    expect(clif.gen).toBe(2)
    expect(clif.hist.length).toBe(1)
    expect(clif.hist.current).toEqual(replacement)
    expect((entry.programs.clif as { listing: ClifListing }).listing).toBe(NEW_CLIF)
    expect(unseen.has(clifPane as never)).toBe(true)
    expect(paneCalls).toEqual([])
    expect(drawn()).toBe(3)
  })

  it('holds executable x86-64 asm listing and frames across compiled and swaps atomically on first frames(asm)', () => {
    const entry = freshSession()
    const asm = entry.legs.asm as LegState<AsmState>
    asm.status = { available: true, reason: '' }
    asm.gen = 1
    asm.epoch = 3
    asm.done = 'ended'
    asm.hist.push(SAMPLE_ASM_FRAME as never, 256)
    asm.hist.push(SAMPLE_ASM_FRAME as never, 256)
    entry.programs.asm = { kind: 'listing', listing: OLD_MC, config: X86_CFG, executable: true }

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
      asm: { loaded: () => {}, settled: () => {}, absent: () => {}, target: () => 'x86-64' },
    })

    const base = compiled(null, [])
    replies.onReply({
      ...base,
      gen: 2,
      statuses: {
        ...base.statuses,
        rxm: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        asm: { available: true, reason: '', run: null, cap: null, total_steps: null },
      },
    })

    expect(entry.programs.asm).toEqual({ kind: 'listing', listing: OLD_MC, config: X86_CFG, executable: true })
    expect(paneCalls).toEqual([])
    expect(asm.hist.length).toBe(2)
    expect(asm.epoch).toBe(0)
    expect(asm.gen).toBe(1)
    expect(asm.asmHold).toEqual({ rewinding: false })
    expect(drawn()).toBe(1)

    replies.onReply({
      kind: 'asm-listing',
      gen: 2,
      epoch: 0,
      listing: NEW_MC,
      config: X86_CFG,
      executable: true,
      error: null,
    })
    expect(asm.asmHold?.landing).toEqual({
      gen: 2,
      epoch: 0,
      compiled: { kind: 'listing', listing: NEW_MC, config: X86_CFG, executable: true },
    })
    expect(drawn()).toBe(1)

    const nextFrame = { ...SAMPLE_ASM_FRAME, step: 1 }
    replies.onReply({
      kind: 'frames',
      leg: 'asm',
      gen: 2,
      epoch: 0,
      frames: [nextFrame as never],
      done: null,
    })
    expect(asm.asmHold).toBeUndefined()
    expect(asm.gen).toBe(2)
    expect(asm.hist.length).toBe(1)
    expect(asm.hist.current).toEqual(nextFrame)
    expect(entry.programs.asm).toEqual({ kind: 'listing', listing: NEW_MC, config: X86_CFG, executable: true })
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
    const asm = entry.legs.asm as LegState<AsmState>
    asm.status = { available: true, reason: '' }
    entry.programs.asm = { kind: 'listing', listing: OLD_MC, config: X86_CFG, executable: true }
    const { replies } = driver(entry, {
      asm: { loaded: () => {}, settled: () => {}, absent: () => {}, target: () => 'x86-64' },
    })

    replies.onReply({
      kind: 'frames',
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
        rxm: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        asm: { available: true, reason: '', run: null, cap: null, total_steps: null },
      },
    })

    expect({ hold: asm.asmHold, length: asm.hist.length, done: asm.done }).toEqual({
      hold: { rewinding: false },
      length: 2,
      done: 'stack-full',
    })
    const ended = { ...SAMPLE_ASM_FRAME, step: 7, next: null }
    expect(asm.hist.newest).toEqual(ended)

    replies.onReply({
      kind: 'asm-listing',
      gen: 2,
      epoch: 0,
      listing: NEW_MC,
      config: X86_CFG,
      executable: true,
      error: null,
    })
    expect(asm.asmHold?.landing).toEqual({
      gen: 2,
      epoch: 0,
      compiled: { kind: 'listing', listing: NEW_MC, config: X86_CFG, executable: true },
    })
    expect(asm.hist.newest).toEqual(ended)
  })

  it('holds non-executable arm64 asm listing across compiled and swaps directly on asm-listing(executable: false)', () => {
    const entry = freshSession()
    const asm = entry.legs.asm as LegState<AsmState>
    asm.status = { available: false, reason: '' }
    entry.programs.asm = { kind: 'listing', listing: OLD_ARM64, config: ARM64_CFG, executable: false }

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
    let absentCalls = 0
    let settledCalls = 0
    let target: 'x86-64' | 'arm64' = 'arm64'
    const { replies, drawn } = driver(entry, {
      panes,
      unseen,
      asm: {
        loaded: () => {},
        settled: () => {
          settledCalls += 1
        },
        absent: () => {
          absentCalls += 1
        },
        target: () => target,
      },
    })

    const base = compiled(null, [])
    replies.onReply({
      ...base,
      gen: 2,
      statuses: {
        ...base.statuses,
        rxm: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        asm: { available: false, reason: '', run: null, cap: null, total_steps: null },
      },
    })

    expect(entry.programs.asm).toEqual({ kind: 'listing', listing: OLD_ARM64, config: ARM64_CFG, executable: false })
    expect(paneCalls).toEqual([])
    expect(asm.epoch).toBe(0)
    expect(asm.asmHold).toEqual({ rewinding: false })
    expect(settledCalls).toBe(1)
    expect(drawn()).toBe(1)

    replies.onReply({
      kind: 'asm-listing',
      gen: 2,
      epoch: 0,
      listing: NEW_ARM64,
      config: ARM64_CFG,
      executable: false,
      error: null,
    })

    expect(asm.asmHold).toBeUndefined()
    expect(entry.programs.asm).toEqual({ kind: 'listing', listing: NEW_ARM64, config: ARM64_CFG, executable: false })
    expect((entry.programs.asm as { listing: unknown }).listing).toBe(NEW_ARM64)
    expect(unseen.has(asmPane as never)).toBe(true)
    expect(paneCalls).toEqual([])
    expect(absentCalls).toBe(1)
    expect(drawn()).toBe(2)

    // If the active target changed away from arm64 before compiled, compiled clears rather than holding arm64.
    target = 'x86-64'
    replies.onReply({
      ...base,
      gen: 3,
      statuses: {
        ...base.statuses,
        rxm: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        asm: { available: true, reason: '', run: null, cap: null, total_steps: null },
      },
    })
    expect(entry.programs.asm).toBeNull()
    expect(asm.asmHold).toBeUndefined()
    expect(paneCalls).toEqual([null])
    expect(settledCalls).toBe(2)
  })

  it('clears arm64 asm instead of holding when asm.wanted() is false at compiled', () => {
    const entry = freshSession()
    const asm = entry.legs.asm as LegState<AsmState>
    asm.status = { available: false, reason: '' }
    entry.programs.asm = { kind: 'listing', listing: OLD_ARM64, config: ARM64_CFG, executable: false }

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
      asm: { loaded: () => {}, settled: () => {}, absent: () => {}, target: () => 'arm64', wanted: () => false },
    })

    const base = compiled(null, [])
    replies.onReply({
      ...base,
      gen: 2,
      statuses: {
        ...base.statuses,
        rxm: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        asm: { available: false, reason: '', run: null, cap: null, total_steps: null },
      },
    })

    expect(entry.programs.asm).toBeNull()
    expect(asm.asmHold).toBeUndefined()
    expect(paneCalls).toEqual([null])
  })

  it('clears held clif and asm programs and rings on unavailable compile statuses, no-session, and worker-error', () => {
    const setupHeld = () => {
      const entry = freshSession()
      const clif = entry.legs.clif as LegState<ClifState>
      clif.status = { available: true, reason: '' }
      clif.gen = 1
      clif.hist.push(FACT_95, clifFrameBytes(FACT_95))
      entry.programs.clif = { listing: OLD_CLIF, level: 'as-built' }

      const asm = entry.legs.asm as LegState<AsmState>
      asm.status = { available: true, reason: '' }
      asm.gen = 1
      asm.hist.push(SAMPLE_ASM_FRAME as never, 256)
      entry.programs.asm = { kind: 'listing', listing: OLD_MC, config: X86_CFG, executable: true }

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
        asm: { loaded: () => {}, settled: () => {}, absent: () => {}, target: () => 'x86-64' },
        results: { results: { dataset: {} } as HTMLElement, setProgram: () => {} },
      })
      return { entry, clif, asm, clifCalls, asmCalls, replies }
    }

    // Declined statuses clear held listings and frames.
    {
      const { entry, clif, asm, clifCalls, asmCalls, replies } = setupHeld()
      replies.onReply(compiled(null, []))
      expect(entry.programs.clif).toBeNull()
      expect(entry.programs.asm).toBeNull()
      expect(clif.hist.length).toBe(0)
      expect(asm.hist.length).toBe(0)
      expect(clif.clifHold).toBeUndefined()
      expect(asm.asmHold).toBeUndefined()
      expect(clifCalls).toEqual([null])
      expect(asmCalls).toEqual([null])
    }

    // Declined arm64 compile also clears held arm64 listing.
    {
      const entry = freshSession()
      const asm = entry.legs.asm as LegState<AsmState>
      entry.programs.asm = { kind: 'listing', listing: OLD_ARM64, config: ARM64_CFG, executable: false }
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
        asm: { loaded: () => {}, settled: () => {}, absent: () => {}, target: () => 'arm64' },
      })
      replies.onReply(compiled(null, []))
      expect(entry.programs.asm).toBeNull()
      expect(asm.asmHold).toBeUndefined()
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
          rxm: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
          clif: { available: true, reason: '', run: null, cap: null, total_steps: null },
          asm: { available: true, reason: '', run: null, cap: null, total_steps: null },
        },
      })
      expect(clif.clifHold).toBeDefined()
      expect(asm.asmHold).toBeDefined()

      replies.onReply(errReply)
      expect(entry.programs.clif).toBeNull()
      expect(entry.programs.asm).toBeNull()
      expect(clif.hist.length).toBe(0)
      expect(asm.hist.length).toBe(0)
      expect(clif.clifHold).toBeUndefined()
      expect(asm.asmHold).toBeUndefined()
      expect(clifCalls).toEqual([null])
      expect(asmCalls).toEqual([null])
    }
  })

  it('keeps — recompiling in legControlState across generations without surfacing not run or stale pending', () => {
    const port = fakePort()
    const client = new SessionClient(port, () => undefined, noRepaint)
    const entry = freshSession()
    const clif = entry.legs.clif as LegState<ClifState>
    clif.status = { available: true, reason: '' }
    const gen1 = client.supersede()
    port.deliver({ ...compiled(null, []), gen: gen1 })
    clif.gen = gen1
    clif.hist.push(FACT_95, clifFrameBytes(FACT_95))
    clif.hist.push(FACT_95, clifFrameBytes(FACT_95))
    clif.pending = 42
    entry.programs.clif = { listing: OLD_CLIF, level: 'as-built' }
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
        rxm: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        clif: { available: true, reason: '', run: null, cap: null, total_steps: null },
      },
    })
    replies.onReply({
      ...base,
      gen: gen2,
      statuses: {
        ...base.statuses,
        rxm: { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 },
        clif: { available: true, reason: '', run: null, cap: null, total_steps: null },
      },
    })
    expect(client.awaitingRun, 'precondition: compiled cleared awaitingRun').toBe(false)

    const controls = legControlState(client, clif)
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
    const clif = entry.legs.clif as LegState<ClifState>
    clif.status = { available: true, reason: '' }
    const gen1 = client.supersede()
    port.deliver({ ...compiled(null, []), gen: gen1 })
    clif.gen = gen1
    clif.hist.push({ ...FACT_95, pc: 0 }, clifFrameBytes(FACT_95))
    clif.clifHold = { rewinding: false }
    entry.programs.clif = { listing: OLD_CLIF, level: 'as-built' }

    const gen2 = client.supersede()
    port.deliver({ ...compiled(null, []), gen: gen2 })

    const session: Session = { ...entry, client }

    const index = new LinkIndex({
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
      tmOwner: new Int32Array(),
      rxmOwner: Int32Array.of(99),
    })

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
      view: () => ({ dispatch: () => {} }) as unknown as EditorView,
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
    delete clif.clifHold
    clif.gen = gen2
    draw()
    expect(focusCalls).toEqual([[], [0]])
    expect(hereCalls.at(-1)?.clif).toBe(true)
  })
})

/**
 * **WHAT A RECOMPILE DOES TO THE SESSION'S LLVM MODULE** (LLVM IR view design §4, *Across a recompile*): through the
 * arms that call the page's real `LlvmIr`, and what they tell an llvm view on the page. The store's own cases are
 * `llvm-ir.test.ts`'s; these hold the arms to passing it the rxm leg's availability, which `compiled` alone carries.
 */
describe('an llvm module across a recompile', () => {
  const MODULE: LlvmListing = { functions: [], lines: [{ text: 'define i64 @main() {', pc: null }] }

  /** The session with generation 1's module answered, an llvm view of it on the page, and the arms over both. */
  function moduleShown() {
    const entry = freshSession()
    const ir = new LlvmIr({ gen: () => 1, load: () => {}, ask: () => {} })
    ir.compiled(1, true)
    ir.answered({ kind: 'llvm', gen: 1, ir: MODULE, error: null, trapped: false })
    const told: LlvmShown[] = []
    const panes = new PaneCollection()
    panes.add({
      id: 'llvm-0',
      kind: 'llvm',
      slot: new PaneSlot('rxm', 'llvm'),
      host: { isConnected: true } as unknown as HTMLElement,
      pane: { setAnswer: (a: LlvmShown) => told.push(a) } as never,
    })
    const { replies } = driver(entry, {
      panes,
      llvm: ir,
      results: { results: { dataset: {} } as HTMLElement, setProgram: () => {} },
    })
    return { ir, told, replies }
  }

  /** Generation 2's `compiled`, its rxm leg able to run or not. */
  const recompiled = (rxmRuns: boolean): RunReply => {
    const base = compiled(null, [])
    return {
      ...base,
      gen: 2,
      statuses: {
        ...base.statuses,
        rxm: rxmRuns ? { available: true, reason: '', run: 'Running', cap: null, total_steps: 10 } : base.statuses.rxm,
      },
    }
  }

  it('holds the module, and tells the view so, at a `compiled` whose rxm leg can run', () => {
    const { ir, told, replies } = moduleShown()
    replies.onReply(recompiled(true))
    expect(ir.shown()).toEqual({ held: MODULE })
    expect(told).toEqual([{ held: MODULE }])
  })

  it('drops the module at a `compiled` whose rxm leg cannot run, a `no-session` and a `worker-error`', () => {
    for (const reply of [
      recompiled(false),
      { kind: 'no-session', gen: 2, diagnostics: [] } as RunReply,
      { kind: 'worker-error', gen: 2, message: 'boom' } as RunReply,
    ]) {
      const { ir, told, replies } = moduleShown()
      replies.onReply(reply)
      expect(ir.shown(), reply.kind).toBeNull()
      expect(told, reply.kind).toEqual([null])
    }
  })
})
