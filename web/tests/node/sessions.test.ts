import { afterEach, describe, expect, it, vi } from 'vitest'
import type { AsmState } from '../../src/asm-view'
import { DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import type { ControlState } from '../../src/controls'
import { DEFAULT_RXM_KEY, defaultAsmKey, defaultClifKey, defaultTmKey, LAMBDA_KEY } from '../../src/flag-keys'
import { LEGS } from '../../src/legs'
import type { LinkWiring } from '../../src/link-wiring'
import { createPlayer } from '../../src/player'
import type { LegFrame, RecordEnd } from '../../src/protocol'
import { SessionClient } from '../../src/session-client'
import type { LegState, PaneView, Session, SessionLegs } from '../../src/sessions'
import {
  createSession,
  defaultLegKey,
  freshLeg,
  holdAsmLeg,
  holdClifLeg,
  legControlState,
  PaneSlot,
  rekeyLeg,
  resetLegs,
  rewindLeg,
  startRun,
} from '../../src/sessions'
import { createTransport } from '../../src/transport'
import type { ClifState, LambdaState, RxmState, TmState } from '../../src/types'
import { FACT_95 } from './clif-frames'
import { clock } from './frame-clock'
import { legState } from './leg-fixture'
import { frameOf } from './rxm-fixtures'
import { fakeClient, fakePort, lambdaFrame, noRepaint, noSessionReply, paint } from './session-fixtures'
import { tmFrame } from './tm-machines'

/**
 * A pane slot's resolution and the legs' operations, driven without a browser.
 *
 * The production path is shared instead of re-implemented: `draw.ts`'s per-pane loop calls exactly
 * `slot.resolve(session)` and `slot.render(session, pane, leg)`, which is what the `it`s below call.
 *
 * Section citations here are the 5d-i design's unless they name another.
 */

/**
 * The program's session, its legs seeded with the frames given, and with any client or leg `own` gives in place of
 * the one it would build.
 */
const TM_KEY = defaultTmKey('unary', null)
const CLIF_KEY = defaultClifKey('as-built')
const ASM_KEY = defaultAsmKey(DEFAULT_ASM_CONFIG)

function session(
  opts: { lambda?: string[]; rxm?: number[]; tm?: number[] } = {},
  own: { client?: SessionClient; legs?: Partial<Record<string, LegState<unknown>>> } = {},
): Session {
  const lambda = legState<LambdaState>(true, 1_000_000)
  for (const [i, text] of (opts.lambda ?? []).entries()) lambda.hist.push(lambdaFrame(text, i), 1)
  const rxm = legState<RxmState>(true, 1_000_000)
  for (const [i, pc] of (opts.rxm ?? []).entries()) rxm.hist.push(frameOf({ step: i, pc }), 1)
  const tm = legState<TmState>(true, 1_000_000)
  for (const s of opts.tm ?? []) tm.hist.push(tmFrame(s, 0, '_'), 1)
  const legs: SessionLegs = new Map<string, LegState<LegFrame[keyof LegFrame]>>([
    [LAMBDA_KEY, lambda],
    [DEFAULT_RXM_KEY, rxm],
    [TM_KEY, tm],
    [CLIF_KEY, legState<ClifState>(true, 1_000_000)],
    [ASM_KEY, legState<AsmState>(true, 1_000_000)],
  ])
  for (const [key, leg] of Object.entries(own.legs ?? {})) {
    if (leg !== undefined) legs.set(key, leg as LegState<LambdaState | RxmState | TmState | ClifState | AsmState>)
  }
  return createSession(own.client ?? fakeClient(), { legs })
}

/** A `PaneView` that records its render calls instead of touching a DOM. */
function recorder<T>() {
  const frames: (T | null)[] = []
  const controls: ControlState[] = []
  const view: PaneView<T> = {
    render: (frame, c) => {
      frames.push(frame)
      controls.push(c)
    },
    setLayoutControls: (_canClose, _tiled, _choices) => {},
    setStepsShown: (_shown) => {},
  }
  return { view, frames, controls }
}

describe('PaneSlot', () => {
  /**
   * EACH SLOT DRAWS ITS OWN KIND'S LEG, painted in the same pass and asserted together. The two legs hold frames of
   * two shapes, so a slot that resolved the other leg would hand its pane the other shape.
   */
  it('renders a λ slot and a TM slot of the session into two panes at the same time', () => {
    const s = session({ lambda: ['(λx. x) 1'], tm: [3] })
    const lambda = new PaneSlot('lambda')
    const tm = new PaneSlot('tm', 'tm', TM_KEY)
    const paneL = recorder<LambdaState>()
    const paneT = recorder<TmState>()

    paint(s, lambda, paneL.view)
    paint(s, tm, paneT.view)

    expect(paneL.frames.at(-1)?.text).toBe('(λx. x) 1')
    expect(paneT.frames.at(-1)).toEqual(tmFrame(3, 0, '_'))
  })

  /** **ONE LEG, TWO KINDS.** An llvm view draws the rxm leg, so its slot resolves that leg and keeps its own kind. */
  it('resolves the rxm leg for an llvm slot and keeps the llvm kind', () => {
    const s = session({ rxm: [4] })
    const llvm = new PaneSlot('rxm', 'llvm')
    expect([llvm.leg, llvm.kind]).toEqual(['rxm', 'llvm'])
    expect(llvm.resolve(s)).toBe(s.leg(DEFAULT_RXM_KEY))
  })

  it('pane_slots_share_a_leg_for_equal_keys_and_separate_for_distinct_keys', () => {
    const s = session()
    const rxmA = new PaneSlot('rxm', 'rxm', 'rxm:0')
    const rxmB = new PaneSlot('rxm', 'rxm', 'rxm:0')
    const rxmOpt = new PaneSlot('rxm', 'rxm', 'rxm:1f')
    const llvmOpt = new PaneSlot('rxm', 'llvm', 'rxm:1f')

    expect(rxmA.key).toBe('rxm:0')
    expect(rxmA.rxmKey).toBe('rxm:0')
    expect(rxmA.resolve(s)).toBe(rxmB.resolve(s))
    expect(rxmOpt.resolve(s)).not.toBe(rxmA.resolve(s))
    expect(llvmOpt.resolve(s)).toBe(rxmOpt.resolve(s))
    expect(llvmOpt.key).toBe('rxm:1f')
    expect(llvmOpt.rxmKey).toBe('rxm:1f')
  })

  // `controlState`'s output is the slot's job (so this test and the app share one implementation), so
  // the step readout has to come from the resolved leg's own head.
  it('drives the control strip from the leg it resolved, not from a shared head', () => {
    const s = session({ lambda: ['a', 'b', 'c'], tm: [0] })
    const lambda = new PaneSlot('lambda')
    const tm = new PaneSlot('tm', 'tm', TM_KEY)
    const paneL = recorder<LambdaState>()
    const paneT = recorder<TmState>()

    s.leg<'lambda'>(LAMBDA_KEY).hist.seek(1)
    paint(s, lambda, paneL.view)
    paint(s, tm, paneT.view)

    expect(paneL.controls.at(-1)?.stepText).toBe('step 1')
    expect(paneT.controls.at(-1)?.stepText).toBe('step 0')
  })
})

describe('resetLegs', () => {
  it('clears every leg the session has, stops its playback and puts its epoch back to 0', () => {
    const e = session({ lambda: ['a', 'b'], tm: [0, 1] })
    const lambdaLeg = e.leg<'lambda'>(LAMBDA_KEY)
    const tmLeg = e.leg<'tm'>(TM_KEY)
    lambdaLeg.done = 'ended'
    lambdaLeg.playing = true
    lambdaLeg.epoch = 2
    tmLeg.epoch = 1

    resetLegs(e.legs, new Map(), 'not compiled')

    expect(lambdaLeg.hist.length).toBe(0)
    expect(tmLeg.hist.length).toBe(0)
    expect(lambdaLeg.done).toBe(null)
    expect(lambdaLeg.playing).toBe(false)
    expect([lambdaLeg.epoch, tmLeg.epoch]).toEqual([0, 0])
    expect(lambdaLeg.status).toEqual({ available: false, reason: 'not compiled' })
    expect(tmLeg.status).toEqual({ available: false, reason: 'not compiled' })
  })

  /**
   * THE THIRD LEG TOO. A recompile that left the rxm leg's frames would step through a program the editor no longer
   * holds; the loop reads `LEGS`, and this holds it to the rxm leg as well.
   */
  it('clears every leg, rxm included, and gives each the status its reply sent', () => {
    const e = session({ lambda: ['a'], rxm: [0, 1, 2], tm: [0] })
    const rxmLeg = e.leg<'rxm'>(DEFAULT_RXM_KEY)
    rxmLeg.done = 'capped'
    rxmLeg.playing = true
    rxmLeg.epoch = 3

    resetLegs(e.legs, new Map([[DEFAULT_RXM_KEY, { available: false, reason: 'lowering failed' }]]), 'not compiled')

    expect(rxmLeg.hist.length).toBe(0)
    expect(rxmLeg.done).toBe(null)
    expect(rxmLeg.playing).toBe(false)
    expect(rxmLeg.epoch).toBe(0)
    expect(rxmLeg.status).toEqual({ available: false, reason: 'lowering failed' })
    expect(e.leg(LAMBDA_KEY).status).toEqual({ available: false, reason: 'not compiled' })
  })

  it('holds clif and asm legs across recompile when named in hold', () => {
    const clif = legState<ClifState>(true, 1_000_000)
    clif.hist.push(FACT_95, 1)
    clif.done = 'ended'
    clif.playing = true
    clif.running = true
    clif.runAfterHold = true
    clif.epoch = 2
    clif.total = 40
    clif.totalCapped = true
    clif.clifHold = { rewinding: true, linkStep: 5 }

    const asm = legState<never>(false, 1_000_000)
    asm.done = null
    asm.epoch = 1

    resetLegs(
      session({}, { legs: { [CLIF_KEY]: clif, [ASM_KEY]: asm } }).legs,
      new Map([
        [CLIF_KEY, { available: true, reason: '' }],
        [ASM_KEY, { available: false, reason: 'rxm failed' }],
      ]),
      '',
      new Set([CLIF_KEY, ASM_KEY]),
    )

    expect(clif.hist.length).toBe(1)
    expect(clif.done).toBe('ended')
    expect(clif.status).toEqual({ available: true, reason: '' })
    expect(clif.epoch).toBe(0)
    expect(clif.playing).toBe(false)
    expect(clif.running).toBe(false)
    expect(clif.runAfterHold).toBeUndefined()
    expect(clif.total).toBeNull()
    expect(clif.totalCapped).toBe(false)
    expect(clif.clifHold).toEqual({ rewinding: false })

    expect(asm.status).toEqual({ available: false, reason: '' })
    expect(asm.epoch).toBe(0)
    expect(asm.asmHold).toEqual({ rewinding: false })
  })
})

/** A transport over `s` for its step handlers alone: everything else it is given is inert. */
const stepTransport = (s: Session) =>
  createTransport({
    session: s,
    draw: () => undefined,
    speed: () => 8,
    setSpeed: () => undefined,
    linkWiring: () => ({}) as LinkWiring,
    heads: () => undefined,
  })

/**
 * **A STEP GESTURE TAKES THE LEG FROM ITS LINK** — Plan 7 part 6a spec §5.4 names five: stepping back, stepping
 * forward, play, restart and continue. Each resolves its leg through `transport.ts`'s `taken`, which deletes
 * `LegState.pending`, so the link no longer takes the leg to its step. One case for each, through the
 * production handlers, since a handler that resolved its leg some other way would leave the link's step in force.
 * `tests/browser/share-positions.test.ts` holds the gesture a user makes; this holds that each of the five does it.
 */
describe('a step gesture on a leg with a position pending', () => {
  afterEach(() => vi.unstubAllGlobals())

  const GESTURES = [
    ['back', 'back'],
    ['forward', 'forward'],
    ['play', 'play'],
    ['restart', 'restart'],
    ['continue', 'extend'],
  ] as const

  it.each(GESTURES)('is taken from the link by %s', (_, gesture) => {
    // THE PLAYER SCHEDULES ITS LOOP ON ANIMATION FRAMES, which node has none of, and nothing here runs one.
    vi.stubGlobal('requestAnimationFrame', () => 0)
    const s = session({ lambda: ['a', 'b', 'c'] })
    const transport = stepTransport(s)
    const slot = new PaneSlot('lambda')
    const lambda = slot.resolve(s)
    lambda.pending = 3000
    expect(lambda.pending).toBe(3000)
    transport.events(slot)[gesture]()
    expect(lambda.pending).toBeUndefined()
    expect('pending' in lambda).toBe(false)
  })
})

/**
 * **▶, ⏭, ⏵, ◀ AND ↺ THROUGH THE PRODUCTION HANDLERS** (hidden-recording spec §4.1, §5.7, §6), over a client whose
 * posts are kept: `▶` at the newest step owes the leg one step, and asks the worker for more only past a stop it can
 * record further from; `⏭` runs a recording not ended, following it, and pressed again stops it; `◀`, `▶`, `⏵` and
 * `↺` stop the run first. A chunk of 256 frames then shows how far each moved the head, and whether it still follows.
 */
describe('▶, ⏭, ⏵, ◀ and ↺ on a leg', () => {
  afterEach(() => vi.unstubAllGlobals())

  const setup = (done: RecordEnd | null) => {
    // THE PLAYER SCHEDULES ITS LOOP ON ANIMATION FRAMES, which node has none of, and nothing here runs one.
    vi.stubGlobal('requestAnimationFrame', () => 0)
    const port = fakePort()
    const client = new SessionClient(port, () => undefined, noRepaint)
    const tm = legState<TmState>(true, 1_000_000)
    for (let i = 0; i < 6; i += 1) tm.hist.push(tmFrame(0, i, '_'), 1)
    tm.done = done
    const gen = client.supersede()
    port.deliver({ kind: 'frames', key: 'tm:0:unary:auto', leg: 'tm', gen, epoch: 0, frames: [], done: null })
    tm.gen = gen
    const on = stepTransport(session({}, { client, legs: { [TM_KEY]: tm } })).events(new PaneSlot('tm', 'tm', TM_KEY))
    const chunk = (): void => {
      for (let i = 0; i < 256; i += 1) tm.hist.push(tmFrame(0, i, '_'), 1)
    }
    const state = () => legControlState(client, tm)
    return { port, client, tm, on, chunk, state }
  }
  const RUN = { kind: 'run', gen: 1, key: TM_KEY, epoch: 0, to: null }
  const STOP = { kind: 'stop', gen: 1, key: TM_KEY, epoch: 0 }

  it('▶ at the newest step of a run still recording owes one step and asks for nothing: a chunk moves the head one', () => {
    const { port, tm, on, chunk } = setup(null)
    tm.hist.seek(5)
    on.forward()
    expect({ sent: port.sent, owed: tm.hist.stepOwed }).toEqual({ sent: [], owed: true })
    chunk()
    expect(tm.hist.currentStep).toBe(6)
  })

  it('▶ at the newest step of a `capped` stop posts an extend and owes one step: a chunk moves the head one', () => {
    const { port, tm, on, chunk } = setup('capped')
    tm.hist.seek(5)
    on.forward()
    expect(port.sent).toEqual([{ kind: 'extend', gen: 1, key: TM_KEY, epoch: 0 }])
    chunk()
    expect(tm.hist.currentStep).toBe(6)
  })

  it('⏭ posts a run and follows, on a recording not ended', () => {
    const { port, tm, on, chunk, state } = setup(null)
    on.toNewest()
    expect({ sent: port.sent, running: tm.running, step: tm.hist.currentStep }).toEqual({
      sent: [RUN],
      running: true,
      step: 5,
    })
    expect(state().running, 'its control state').toBe(true)
    chunk()
    expect(tm.hist.currentStep, 'the newest step after the chunk').toBe(261)
  })

  it('⏭ again posts a stop and stops following: a chunk leaves the head where the stop found it', () => {
    const { port, tm, on, chunk, state } = setup(null)
    on.toNewest()
    on.toNewest()
    expect({ sent: port.sent, running: tm.running, control: state().running }).toEqual({
      sent: [RUN, STOP],
      running: false,
      control: false,
    })
    chunk()
    expect(tm.hist.currentStep).toBe(5)
  })

  it.each(['ended', 'capped'] as const)(
    '⏭ at a leg whose end is %s seeks to its newest step and posts nothing',
    (done) => {
      const { port, tm, on } = setup(done)
      on.toNewest()
      expect({ sent: port.sent, running: tm.running, step: tm.hist.currentStep }).toEqual({
        sent: [],
        running: false,
        step: 5,
      })
    },
  )

  it.each([
    ['◀', 'back', 4, 4],
    ['▶', 'forward', 5, 6],
    ['⏵', 'play', 5, 5],
  ] as const)(
    '%s during a run posts a stop first, and a chunk leaves the head where it put it',
    (_, gesture, at, after) => {
      const { port, tm, on, chunk } = setup(null)
      on.toNewest()
      on[gesture]()
      expect({ sent: port.sent, running: tm.running, step: tm.hist.currentStep }).toEqual({
        sent: [RUN, STOP],
        running: false,
        step: at,
      })
      chunk()
      expect(tm.hist.currentStep).toBe(after)
    },
  )

  /**
   * **↺ ENDS A RUN ON ITS SEEK TOO** (spec §6), where step 0 is still kept and no rewind would end it in the worker.
   */
  it('↺ during a run with step 0 kept posts a stop, ends the run and seeks to step 0', () => {
    const { port, tm, on, chunk, state } = setup(null)
    on.toNewest()
    on.restart()
    expect({ sent: port.sent, running: tm.running, control: state().running, step: tm.hist.currentStep }).toEqual({
      sent: [RUN, STOP],
      running: false,
      control: false,
      step: 0,
    })
    chunk()
    expect(tm.hist.currentStep).toBe(0)
  })

  it.each([
    ['◀', 'back', false],
    ['▶', 'forward', false],
    ['⏭', 'toNewest', false],
    ['↺', 'restart', true],
  ] as const)('%s (%s) on a playing leg leaves it playing: %s', (_, gesture, playing) => {
    const { tm, on } = setup('ended')
    tm.hist.seek(2)
    on.play()
    expect(tm.playing, 'precondition: ⏵ plays').toBe(true)
    on[gesture]()
    expect(tm.playing).toBe(playing)
  })

  /**
   * **A RECOMPILE'S BUILD ENDS THE RUN IN THE WORKER**, and a `stop` would go out under the new generation, where it
   * would end the new program's run.
   */
  it('◀ after a recompile is claimed ends the run and posts no stop', () => {
    const { port, client, tm, on } = setup(null)
    on.toNewest()
    expect(port.sent, 'precondition: ⏭ runs').toEqual([RUN])
    client.supersede()
    on.back()
    expect({ sent: port.sent, running: tm.running }).toEqual({ sent: [RUN], running: false })
  })

  /** Review Focus 1: a recompile while `⏭` runs opens the new program on step 0, not running and not following. */
  it('a reset ends a run', () => {
    const { tm, on, chunk, state } = setup(null)
    on.toNewest()
    resetLegs(session({}, { legs: { [TM_KEY]: tm } }).legs, new Map([[TM_KEY, { available: true, reason: '' }]]))
    expect({ running: tm.running, control: state().running }).toEqual({ running: false, control: false })
    chunk()
    expect(tm.hist.currentStep).toBe(0)
  })
})

/**
 * **A HELD CLIF RING IS POSTED NOTHING** (hidden-recording spec §6): `⏭` pressed on it waits, reading as running, to
 * run when the hold ends (`replies.test.ts` has that end), and a second press drops the wait; `▶` at its newest step,
 * where `done` is `null`, owes the step and waits as `⏭` does.
 */
describe('⏭ and ▶ on a held CLIF leg', () => {
  const setup = () => {
    const port = fakePort()
    const client = new SessionClient(port, () => undefined, noRepaint)
    const clif = legState<ClifState>(true, 1_000_000)
    const gen = client.supersede()
    port.deliver({ kind: 'frames', key: 'clif:0:none', leg: 'clif', gen, epoch: 0, frames: [], done: null })
    clif.gen = gen
    for (let i = 0; i < 3; i += 1) clif.hist.push(FACT_95, 1)
    holdClifLeg(clif, undefined)
    const on = stepTransport(session({}, { client, legs: { [CLIF_KEY]: clif } })).events(new PaneSlot('clif'))
    const state = () => legControlState(client, clif)
    return { port, client, clif, on, state }
  }

  it('⏭ posts nothing and waits, and a second press drops the wait', () => {
    const { port, clif, on, state } = setup()
    on.toNewest()
    expect({ sent: port.sent, after: clif.runAfterHold, running: state().running }).toEqual({
      sent: [],
      after: true,
      running: true,
    })
    on.toNewest()
    expect({ sent: port.sent, after: clif.runAfterHold, running: state().running }).toEqual({
      sent: [],
      after: undefined,
      running: false,
    })
  })

  it.each(['awaiting', 'after-compiled'] as const)(
    '⏭ during a cross-generation hold (%s) seeks locally without setting runAfterHold',
    (phase) => {
      const { port, client, clif, on, state } = setup()
      clif.hist.seek(0)
      if (phase === 'awaiting') clif.runAfterHold = true
      const nextGen = client.supersede()
      if (phase === 'after-compiled') {
        port.deliver({
          kind: 'frames',
          key: 'clif:0:none',
          leg: 'clif',
          gen: nextGen,
          epoch: 0,
          frames: [],
          done: null,
        })
        expect(client.awaitingRun, 'precondition: compiled cleared awaitingRun').toBe(false)
      }
      expect({ recompiling: state().recompiling, canToNewest: state().canToNewest }).toEqual({
        recompiling: true,
        canToNewest: true,
      })
      on.toNewest()
      expect({
        sent: port.sent,
        head: clif.hist.head,
        after: clif.runAfterHold,
        running: state().running,
        canToNewest: state().canToNewest,
      }).toEqual({
        sent: [],
        head: 2,
        after: undefined,
        running: false,
        canToNewest: false,
      })
    },
  )

  it('▶ at the newest step of a recording not ended owes the step and posts nothing', () => {
    const { port, clif, on, state } = setup()
    clif.hist.seek(2)
    expect(state().canForward, 'precondition: ▶ is live').toBe(true)
    on.forward()
    expect({ sent: port.sent, owed: clif.hist.stepOwed, canForward: state().canForward }).toEqual({
      sent: [],
      owed: true,
      canForward: false,
    })
  })
})

/**
 * **ONE START FOR EVERY RUN** (`startRun`): `⏭`'s, one that waited on a hold, and a link's, each posted only while the
 * worker holds the leg's recording, and never on a held CLIF ring.
 */
describe('startRun', () => {
  const setup = () => {
    const port = fakePort()
    const client = new SessionClient(port, () => undefined, noRepaint)
    const clif = legState<ClifState>(true, 1_000_000)
    const gen = client.supersede()
    port.deliver({ kind: 'frames', key: 'clif:0:none', leg: 'clif', gen, epoch: 0, frames: [], done: null })
    clif.gen = gen
    for (let i = 0; i < 3; i += 1) clif.hist.push(FACT_95, 1)
    const runs = () => port.sent.filter((m) => m.kind === 'run')
    /** Each report of the heads, as the number of runs posted before it and where the leg's head stood. */
    const reports: { runs: number; head: number }[] = []
    const report = () => reports.push({ runs: runs().length, head: clif.hist.head })
    return { client, clif, gen, runs, reports, report }
  }

  /**
   * **THE HEADS ARE REPORTED WITH THE RUN** (spec §5.7): the worker paces the run to the head now on the newest frame.
   */
  it('runs the leg to `to`: `running` set, the ring following, the `run` posted, and the heads reported', () => {
    const { client, clif, gen, runs, reports, report } = setup()
    expect(startRun(clif, 'clif', client, 7, report)).toBe(true)
    expect({ runs: runs(), running: clif.running, head: clif.hist.head, reports }).toEqual({
      runs: [{ kind: 'run', gen, key: 'clif', epoch: 0, to: 7 }],
      running: true,
      head: 2,
      reports: [{ runs: 1, head: 2 }],
    })
  })

  it('posts nothing on a held CLIF ring', () => {
    const { client, clif, runs, reports, report } = setup()
    holdClifLeg(clif, undefined)
    expect(startRun(clif, 'clif', client, 7, report)).toBe(false)
    expect({ runs: runs(), running: clif.running, reports }).toEqual({ runs: [], running: false, reports: [] })
  })

  it('posts nothing while a compile is awaited', () => {
    const { client, clif, runs, reports, report } = setup()
    clif.gen = client.supersede()
    expect(client.awaitingRun, 'precondition: a compile awaited').toBe(true)
    expect(startRun(clif, 'clif', client, 7, report)).toBe(false)
    expect({ runs: runs(), running: clif.running, reports }).toEqual({ runs: [], running: false, reports: [] })
  })

  it('posts nothing for frames of a generation the client has moved past', () => {
    const { client, clif, runs, reports, report } = setup()
    clif.gen -= 1
    expect(client.awaitingRun, 'precondition: no compile awaited').toBe(false)
    expect(startRun(clif, 'clif', client, 7, report)).toBe(false)
    expect({ runs: runs(), running: clif.running, reports }).toEqual({ runs: [], running: false, reports: [] })
  })
})

describe('freshLeg', () => {
  /**
   * The ring's budget is `bytes`: three 6-byte frames under 10 keep the newest two, which a larger budget would not.
   */
  it('builds each leg empty, unplayed, unshown, at epoch and generation 0, with a copy of the status given', () => {
    const status = { available: false, reason: 'building…' }
    for (const leg of LEGS) {
      const fresh = freshLeg(leg, 10, status)
      const { done, playing, shown, epoch, gen, total, totalCapped } = fresh
      expect(
        { length: fresh.hist.length, done, playing, shown, epoch, gen, total, totalCapped, status: fresh.status },
        leg,
      ).toEqual({
        length: 0,
        done: null,
        playing: false,
        shown: false,
        epoch: 0,
        gen: 0,
        total: null,
        totalCapped: false,
        status,
      })
      expect(fresh.status, leg).not.toBe(status)
    }
    const rxm = freshLeg('rxm', 10, status).hist
    rxm.follow(true)
    for (const step of [0, 1, 2]) rxm.push(frameOf({ step }), 6)
    expect({ length: rxm.length, evicted: rxm.evicted }).toEqual({ length: 2, evicted: true })
  })
})

describe('rewindLeg', () => {
  it('raises the epoch by one and empties the ring and its end', () => {
    const tm = session({ tm: [0, 1, 2] }).leg<'tm'>(TM_KEY)
    tm.done = 'capped'
    tm.epoch = 2

    rewindLeg(tm)

    expect({ epoch: tm.epoch, length: tm.hist.length, done: tm.done }).toEqual({ epoch: 3, length: 0, done: null })
  })

  /**
   * **A REWIND ENDS `⏭`'S RUN, AND ON A HELD CLIF LEG THE HOLD AND A `⏭` WAITING ON IT**: the worker records the leg
   * from step 0 under the new epoch, and the recording the hold was replacing is gone with the old one.
   */
  it('ends a run, a hold and a ⏭ waiting on the hold', () => {
    const tm = legState<TmState>(true, 1_000_000)
    tm.running = true
    rewindLeg(tm)
    expect(tm.running, 'a run').toBe(false)

    const clif = legState<ClifState>(true, 1_000_000)
    clif.hist.push(FACT_95, 1)
    holdClifLeg(clif, undefined)
    clif.runAfterHold = true
    rewindLeg(clif)
    expect({ hold: clif.clifHold, after: clif.runAfterHold }).toEqual({ hold: undefined, after: undefined })
  })

  /**
   * **A REWOUND LEG IS RECORDING FROM STEP 0 UNTIL ITS FIRST FRAMES COME**, where an empty ring with no rewind behind
   * it is a leg nothing has run.
   */
  it('reads as recording from step 0 with its ring empty, where an empty leg at epoch 0 reads not run', () => {
    const source = session({ tm: [0, 1, 2] })
    const unrun = session({ tm: [] })
    const tm = source.leg<'tm'>(TM_KEY)
    tm.done = 'ended'
    tm.total = 5_000_000
    tm.totalCapped = true

    rewindLeg(tm)

    const c = legControlState(source.client, tm)
    expect({ rewinding: c.rewinding, waiting: c.waiting, stepText: c.stepText }).toEqual({
      rewinding: true,
      waiting: false,
      stepText: 'step 0 of 5,000,000+ …',
    })
    expect(legControlState(unrun.client, unrun.leg<'tm'>(TM_KEY)).stepText).toBe('not run')
  })
})

/**
 * **A LEG'S RUN LENGTH IS ITS COMPILE'S**: a rewind, which records the same run again, and a clif hold keep it, and
 * only a compile's reset clears it, before the `compiled` arm sets the new one.
 */
describe("a leg's `total` and `totalCapped`", () => {
  const known = <T>(): LegState<T> => {
    const leg = legState<T>(true, 1_000_000)
    leg.total = 5_000_000
    leg.totalCapped = true
    return leg
  }
  const of = (leg: LegState<unknown>) => ({ total: leg.total, totalCapped: leg.totalCapped })

  it('`rewindLeg` and `holdClifLeg` keep `total` and `totalCapped`', () => {
    const tm = known<TmState>()
    const clif = known<ClifState>()

    rewindLeg(tm)
    holdClifLeg(clif, undefined)

    expect({ tm: of(tm), clif: of(clif) }).toEqual({
      tm: { total: 5_000_000, totalCapped: true },
      clif: { total: 5_000_000, totalCapped: true },
    })
  })

  it('`resetLegs` clears them', () => {
    const tm = known<TmState>()

    resetLegs(session({}, { legs: { [TM_KEY]: tm } }).legs, new Map([[TM_KEY, { available: true, reason: '' }]]))

    expect(of(tm)).toEqual({ total: null, totalCapped: false })
  })
})

/**
 * **A HELD EMPTY RING READS AS IT READ WHEN THE FIRST HOLD BEGAN**, through a hold begun during it, until the listing
 * chosen replaces the line with its first frames: a ring a rewind emptied records from step 0, a recompile claimed
 * meanwhile included, when the leg's frames are no longer the client's generation; a ring a compile emptied is not
 * run, though each hold raises its epoch.
 */
describe('holdClifLeg', () => {
  const setup = () => {
    const port = fakePort()
    const client = new SessionClient(port, () => undefined, noRepaint)
    const clif = legState<ClifState>(true, 1_000_000)
    const line = () => legControlState(client, clif).stepText
    /** Claim a run and answer it, as its first reply does, which ends the client's wait. */
    const answered = () => {
      const gen = client.supersede()
      port.deliver({ kind: 'frames', key: 'clif:0:none', leg: 'clif', gen, epoch: 0, frames: [], done: null })
      return gen
    }
    return { client, clif, line, answered }
  }

  /**
   * As the `ensure-leg` does in the worker, the hold ends `⏭`'s run, and the run of the new recording waits on it.
   */
  it('ends a run and its following, and keeps a ⏭ waiting on the hold it replaces', () => {
    const { client, clif, answered } = setup()
    clif.gen = answered()
    for (let i = 0; i < 3; i += 1) clif.hist.push(FACT_95, 1)
    expect(
      startRun(clif, 'clif', client, null, () => undefined),
      'precondition: ⏭ runs',
    ).toBe(true)

    holdClifLeg(clif, undefined)
    clif.hist.push(FACT_95, 1)
    expect({ running: clif.running, head: clif.hist.head }).toEqual({ running: false, head: 2 })
    clif.runAfterHold = true
    holdClifLeg(clif, undefined)
    expect(clif.runAfterHold, 'held again').toBe(true)
  })

  it('keeps a ring a rewind emptied recording from step 0', () => {
    const { client, clif, line, answered } = setup()
    clif.gen = answered()
    rewindLeg(clif)
    expect(line(), 'precondition: the rewound ring reads as recording from step 0').toBe('step 0 …')

    holdClifLeg(clif, undefined)
    expect(line(), 'held').toBe('step 0 …')
    holdClifLeg(clif, undefined)
    expect(line(), 'held again').toBe('step 0 …')
    client.supersede()
    expect(line(), 'a recompile claimed during the hold').toBe('step 0 — recompiling')
  })

  it('keeps a ring a compile emptied not run', () => {
    const { clif, line, answered } = setup()
    // THE RING HELD THE RUN BEFORE'S FRAMES, and the compile's run has answered with none of its own yet.
    clif.gen = answered()
    answered()
    resetLegs(session({}, { legs: { [CLIF_KEY]: clif } }).legs, new Map([[CLIF_KEY, { available: true, reason: '' }]]))
    expect(line(), 'precondition: the emptied ring reads not run').toBe('not run')

    holdClifLeg(clif, undefined)
    expect(line(), 'held').toBe('not run')
    holdClifLeg(clif, undefined)
    expect(line(), 'held again').toBe('not run')
  })

  it('keeps — recompiling across generations when held with gen !== client.gen, and suppresses pending', () => {
    const { client, clif, line, answered } = setup()
    clif.gen = answered()
    clif.hist.push(FACT_95, 1)
    clif.hist.push(FACT_95, 1)
    clif.pending = 19

    // Same-generation hold shows link pending rather than recompiling.
    holdClifLeg(clif, undefined)
    expect(line()).toContain('going to step 19 from the link')
    expect(line()).not.toContain('— recompiling')

    // Advancing client generation (after compiled cleared awaitingRun) shows recompiling instead.
    answered()
    expect(client.awaitingRun).toBe(false)
    expect(line()).toContain('— recompiling')
    expect(line()).not.toContain('from the link')
    expect(line()).not.toContain('not run')
  })
})

/**
 * **↺ REWINDS ONLY WHERE STEP 0 WAS DROPPED AND THE WORKER STILL HOLDS THE LEG'S RECORDING**, and seeks everywhere
 * else, where the worker would answer a rewind with nothing the page keeps. Through the production handler, over a
 * client whose posts are kept. Each branch's leg holds six frames of the generation a frames reply answered: `kept` in
 * a ring that holds them all; the rest in one that keeps the newest three. `awaiting` then claims a generation no reply
 * has answered, and `unparsed` one a `no-session` reply answered, which clears `awaitingRun` while the frames stay
 * the generation before.
 */
describe('↺ on a leg', () => {
  const setup = (branch: 'evicted' | 'kept' | 'awaiting' | 'unparsed') => {
    const port = fakePort()
    const client = new SessionClient(port, () => undefined, noRepaint)
    const tm = legState<TmState>(true, branch === 'kept' ? 1_000_000 : 2)
    tm.hist.follow(true)
    for (let i = 0; i < 6; i += 1) tm.hist.push(tmFrame(0, i, '_'), 1)
    tm.hist.seek(tm.hist.length - 1)
    tm.done = 'ended'
    const gen = client.supersede()
    port.deliver({ kind: 'frames', key: 'tm:0:unary:auto', leg: 'tm', gen, epoch: 0, frames: [], done: 'ended' })
    tm.gen = gen
    if (branch === 'awaiting') client.supersede()
    if (branch === 'unparsed') port.deliver(noSessionReply(client.supersede()))
    const restart = stepTransport(session({}, { client, legs: { [TM_KEY]: tm } })).events(
      new PaneSlot('tm', 'tm', TM_KEY),
    ).restart
    return { port, client, tm, restart }
  }

  it('rewinds the leg when step 0 was dropped and its frames are the generation the worker holds', () => {
    const { port, tm, restart } = setup('evicted')
    expect(tm.hist.evicted, 'precondition: the ring dropped step 0').toBe(true)

    restart()

    expect(port.sent).toEqual([{ kind: 'rewind', gen: 1, key: TM_KEY, epoch: 1 }])
    expect({ epoch: tm.epoch, length: tm.hist.length, done: tm.done }).toEqual({ epoch: 1, length: 0, done: null })
  })

  it('seeks to step 0 and posts nothing while step 0 is kept', () => {
    const { port, tm, restart } = setup('kept')
    expect(tm.hist.evicted, 'precondition: the ring kept step 0').toBe(false)

    restart()

    expect({ head: tm.hist.head, step: tm.hist.currentStep, length: tm.hist.length }).toEqual({
      head: 0,
      step: 0,
      length: 6,
    })
    expect({ sent: port.sent, epoch: tm.epoch, done: tm.done }).toEqual({ sent: [], epoch: 0, done: 'ended' })
  })

  it.each([
    ['awaiting', 'a recompile no reply has answered', true],
    ['unparsed', 'an edit the worker answered with no session', false],
  ] as const)('seeks as far back as the ring keeps and posts nothing while %s: %s', (branch, _, awaiting) => {
    const { port, client, tm, restart } = setup(branch)
    expect(
      { evicted: tm.hist.evicted, awaitingRun: client.awaitingRun, behind: tm.gen < client.gen },
      'precondition: step 0 was dropped, and the frames are a generation behind the client',
    ).toEqual({ evicted: true, awaitingRun: awaiting, behind: true })

    restart()

    expect({ head: tm.hist.head, step: tm.hist.currentStep, length: tm.hist.length }).toEqual({
      head: 0,
      step: 3,
      length: 3,
    })
    expect({ sent: port.sent, epoch: tm.epoch, done: tm.done }).toEqual({ sent: [], epoch: 0, done: 'ended' })
  })
})

describe('linkedRowClick during switch holds', () => {
  it.each(['clif', 'asm'] as const)(
    'ignores linkInstr from a held cross-generation %s pane, while same-generation holds and unheld panes still call linkWiring.linkInstr',
    (legKey) => {
      const port = fakePort()
      const client = new SessionClient(port, () => undefined, noRepaint)
      const gen1 = client.supersede()
      port.deliver({
        kind: 'frames',
        key: legKey === 'clif' ? 'clif:0:none' : 'asm:0:none:x86-64',
        leg: legKey,
        gen: gen1,
        epoch: 0,
        frames: [],
        done: null,
      })

      const leg = legState<ClifState | AsmState>(true, 1_000_000)
      leg.gen = gen1
      const s = session({}, { client, legs: { [defaultLegKey(legKey)]: leg } })

      const linkInstrCalls: Array<[number | null, string, string]> = []
      const linkWiring = {
        linkInstr: (pc: number | null, origin: string, rxmKey: string) => {
          linkInstrCalls.push([pc, origin, rxmKey])
        },
      } as unknown as LinkWiring

      const transport = createTransport({
        session: s,
        draw: () => undefined,
        speed: () => 8,
        setSpeed: () => undefined,
        linkWiring: () => linkWiring,
        heads: () => undefined,
      })

      const events = transport.events(new PaneSlot(legKey))
      const holdLeg = () => {
        if (legKey === 'clif') holdClifLeg(leg as LegState<ClifState>, undefined)
        else holdAsmLeg(leg as LegState<AsmState>, undefined)
      }

      // Unheld pane calls linkWiring.linkInstr.
      events.linkInstr?.(3)
      expect(linkInstrCalls).toEqual([[3, legKey, 'rxm:0']])

      // Same-generation switch hold still calls linkWiring.linkInstr.
      holdLeg()
      events.linkInstr?.(4)
      expect(linkInstrCalls).toEqual([
        [3, legKey, 'rxm:0'],
        [4, legKey, 'rxm:0'],
      ])

      // Cross-generation hold (client moved to gen2 while held frames stay at gen1) ignores the click.
      const gen2 = client.supersede()
      port.deliver({
        kind: 'frames',
        key: legKey === 'clif' ? 'clif:0:none' : 'asm:0:none:x86-64',
        leg: legKey,
        gen: gen2,
        epoch: 0,
        frames: [],
        done: null,
      })
      events.linkInstr?.(5)
      expect(linkInstrCalls).toEqual([
        [3, legKey, 'rxm:0'],
        [4, legKey, 'rxm:0'],
      ])

      // Once hold clears and leg advances to client.gen, clicks work again.
      delete leg.clifHold
      delete leg.asmHold
      leg.gen = gen2
      events.linkInstr?.(6)
      expect(linkInstrCalls).toEqual([
        [3, legKey, 'rxm:0'],
        [4, legKey, 'rxm:0'],
        [6, legKey, 'rxm:0'],
      ])
    },
  )
})

describe('Session.dropLeg', () => {
  /**
   * **THE PLAYER HOLDS A LEG BY REFERENCE**, and one still recording is held at its frontier until a frame comes, which
   * none can to a leg out of the session: left playing, it would keep the frame loop and the ring for good.
   */
  it('stops the leg, so that a player holding it at its frontier lets it go', () => {
    const s = session({ tm: [0, 1] })
    const leg = s.leg<'tm'>(TM_KEY)
    leg.running = true
    const c = clock()
    const player = createPlayer({ speed: () => 60, draw: () => undefined, frame: c.frame })
    player.toggle(leg)
    c.run(0)
    c.run(100)
    expect({ done: leg.done, playing: leg.playing, pending: c.pending }, 'precondition: held at its frontier').toEqual({
      done: null,
      playing: true,
      pending: 1,
    })

    s.dropLeg(TM_KEY)
    c.run(200)
    expect({ playing: leg.playing, running: leg.running, pending: c.pending }).toEqual({
      playing: false,
      running: false,
      pending: 0,
    })
    expect(s.legs.has(TM_KEY)).toBe(false)
  })
})

describe('rekeyLeg', () => {
  it('moves the one leg named, its program and its views, and no other leg of its kind', () => {
    const optKey = defaultClifKey('optimized')
    const otherKey = 'clif:1f:none'
    const from = legState<ClifState>(true, 1_000_000)
    const other = legState<ClifState>(true, 1_000_000)
    const fromProg = { listing: { functions: [], rows: [] }, level: 'as-built' as const }
    const otherProg = { listing: { functions: [], rows: [] }, level: 'as-built' as const }
    const s = session()
    // THE OTHER LEG COMES FIRST, so a move of the kind's first leg would take it.
    s.legs.delete(CLIF_KEY)
    s.legs.set(otherKey, other)
    s.legs.set(CLIF_KEY, from)
    s.programs.set(otherKey, otherProg)
    s.programs.set(CLIF_KEY, fromProg)
    const slots = [otherKey, CLIF_KEY, CLIF_KEY].map((key) => new PaneSlot('clif', 'clif', key))
    const others = [...s.legs.keys()].filter((key) => key !== CLIF_KEY)

    rekeyLeg(s, { of: () => slots.map((slot) => ({ slot }) as never) }, 'clif', CLIF_KEY, optKey)

    expect(s.legs.get(optKey)).toBe(from)
    expect(s.legs.get(otherKey)).toBe(other)
    expect([...s.legs.keys()]).toEqual([...others, optKey])
    expect([...s.programs]).toEqual([
      [otherKey, otherProg],
      [optKey, fromProg],
    ])
    expect(slots.map((slot) => slot.key)).toEqual([otherKey, optKey, optKey])
  })

  it('leaves an existing entry at toKey and matching pane slots untouched', () => {
    const optKey = defaultClifKey('optimized')
    const fromLeg = legState<ClifState>(true, 1_000_000)
    const toLeg = legState<ClifState>(true, 1_000_000)
    const fromProg = { listing: { functions: [], rows: [] }, level: 'as-built' as const }
    const toProg = { listing: { functions: [], rows: [] }, level: 'optimized' as const }
    const s = session()
    s.legs.set(CLIF_KEY, fromLeg)
    s.legs.set(optKey, toLeg)
    s.programs.set(CLIF_KEY, fromProg)
    s.programs.set(optKey, toProg)

    const slot = new PaneSlot('clif', 'clif', CLIF_KEY)
    rekeyLeg(s, { of: () => [{ slot } as never] }, 'clif', CLIF_KEY, optKey)

    expect(s.legs.get(CLIF_KEY)).toBe(fromLeg)
    expect(s.legs.get(optKey)).toBe(toLeg)
    expect(s.programs.get(CLIF_KEY)).toBe(fromProg)
    expect(s.programs.get(optKey)).toBe(toProg)
    expect(slot.key).toBe(CLIF_KEY)
  })
})
