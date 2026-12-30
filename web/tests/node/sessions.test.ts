import { afterEach, describe, expect, it, vi } from 'vitest'
import type { AsmState } from '../../src/asm-view'
import { DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import type { ControlState } from '../../src/controls'
import {
  DEFAULT_LLVM_KEY,
  DEFAULT_RXM_KEY,
  defaultAsmKey,
  defaultClifKey,
  defaultTmKey,
  LAMBDA_KEY,
} from '../../src/flag-keys'
import { LEGS } from '../../src/legs'
import type { Clicked } from '../../src/link'
import type { LinkWiring } from '../../src/link-wiring'
import { createPlayer } from '../../src/player'
import type { LegFrame, RecordEnd } from '../../src/protocol'
import { SessionClient } from '../../src/session-client'
import type { LegState, PaneView, Session, SessionLegs } from '../../src/sessions'
import {
  createSession,
  defaultLegKey,
  freshLeg,
  legControlState,
  PaneSlot,
  resetLegs,
  rewindLeg,
  startRun,
} from '../../src/sessions'
import { createTransport } from '../../src/transport'
import type { ClifState, LambdaState, LlvmState, RxmState, TmState } from '../../src/types'
import { FACT_95 } from './clif-frames'
import { clock } from './frame-clock'
import { legState } from './leg-fixture'
import { llvmFrame } from './llvm-frames'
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
    const tm = new PaneSlot('tm', TM_KEY)
    const paneL = recorder<LambdaState>()
    const paneT = recorder<TmState>()

    paint(s, lambda, paneL.view)
    paint(s, tm, paneT.view)

    expect(paneL.frames.at(-1)?.text).toBe('(λx. x) 1')
    expect(paneT.frames.at(-1)).toEqual(tmFrame(3, 0, '_'))
  })

  it('resolves a leg of its own for an llvm slot, over the rxm run it is built from', () => {
    const s = session({ rxm: [4] })
    const llvm = new PaneSlot('llvm')
    expect([llvm.key, llvm.rxmKey]).toEqual([DEFAULT_LLVM_KEY, DEFAULT_RXM_KEY])
    expect(llvm.resolve(s)).toBe(s.leg(DEFAULT_LLVM_KEY))
    expect(llvm.resolve(s)).not.toBe(s.leg(DEFAULT_RXM_KEY))
  })

  it('pane_slots_share_a_leg_for_equal_keys_and_separate_for_distinct_keys', () => {
    const s = session()
    const rxmA = new PaneSlot('rxm', 'rxm:0')
    const rxmB = new PaneSlot('rxm', 'rxm:0')
    const rxmOpt = new PaneSlot('rxm', 'rxm:1f')

    expect(rxmA.key).toBe('rxm:0')
    expect(rxmA.rxmKey).toBe('rxm:0')
    expect(rxmA.resolve(s)).toBe(rxmB.resolve(s))
    expect(rxmOpt.resolve(s)).not.toBe(rxmA.resolve(s))
    expect(rxmOpt.rxmKey).toBe('rxm:1f')
  })

  // `controlState`'s output is the slot's job (so this test and the app share one implementation), so
  // the step readout has to come from the resolved leg's own head.
  it('drives the control strip from the leg it resolved, not from a shared head', () => {
    const s = session({ lambda: ['a', 'b', 'c'], tm: [0] })
    const lambda = new PaneSlot('lambda')
    const tm = new PaneSlot('tm', TM_KEY)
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

  /** `LinkPositions` drops the step pending on the run chosen alone, and a view can still show another. */
  it('drops the step a link was taking each leg to, on a leg it holds too', () => {
    const s = session({ tm: [0, 1] })
    const legs = [s.leg(TM_KEY), s.leg('tm:0:binary:auto'), s.leg(CLIF_KEY)]
    for (const leg of legs) leg.pending = 5
    resetLegs(s.legs, new Map(), '', new Set([CLIF_KEY]))
    expect(legs.map((leg) => leg.pending)).toEqual([undefined, undefined, undefined])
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
    clif.pressedAhead.set(new PaneSlot('clif'), { button: '⏭', nth: 1 })
    clif.epoch = 2
    clif.total = 40
    clif.totalCapped = true
    clif.hold = { rewinding: true }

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
    expect(clif.pressedAhead.size).toBe(0)
    expect(clif.total).toBeNull()
    expect(clif.totalCapped).toBe(false)
    expect(clif.hold).toEqual({ rewinding: false })

    expect(asm.status).toEqual({ available: false, reason: '' })
    expect(asm.epoch).toBe(0)
    expect(asm.hold).toEqual({ rewinding: false })
  })

  /**
   * The view's own stops are what it goes back by, here every frame but those of steps 3 to 6, and a view of another
   * run, whose stops are others, has no say.
   */
  it.each([
    [
      'a run to the end followed',
      (leg: LegState<LlvmState>) => {
        leg.running = true
      },
    ],
    [
      '▶ waited for',
      (leg: LegState<LlvmState>) => {
        leg.hist.awaitStep(({ step }) => step < 3 || step > 6)
      },
    ],
  ])('takes the head of a held llvm leg back to its last stop, where %s the next', (_, waits) => {
    const leg = legState<LlvmState>(true, 1_000_000)
    for (let step = 0; step <= 5; step += 1) leg.hist.push(llvmFrame({ step }), 1)
    leg.hist.seek(5)
    const slot = new PaneSlot('llvm')
    slot.setStops(({ step }) => step < 3 || step > 6)
    const elsewhere = new PaneSlot('llvm', 'llvm:1f')
    elsewhere.setStops(({ step }) => step === 0)
    const { legs } = session({}, { legs: { [DEFAULT_LLVM_KEY]: leg } })
    waits(leg)

    resetLegs(legs, new Map(), '', new Set([DEFAULT_LLVM_KEY]), [elsewhere, slot] as never)
    expect(leg.hold, 'precondition: held').toEqual({ rewinding: false })
    expect([leg.hist.currentStep, leg.hist.length, leg.hist.stepOwed]).toEqual([2, 6, false])
  })

  it('leaves the head of a held leg that rests inside a setup where it is', () => {
    const leg = legState<LlvmState>(true, 1_000_000)
    for (let step = 0; step <= 5; step += 1) leg.hist.push(llvmFrame({ step }), 1)
    leg.hist.seek(4)
    const slot = new PaneSlot('llvm')
    slot.setStops(({ step }) => step < 3)
    resetLegs(session({}, { legs: { [DEFAULT_LLVM_KEY]: leg } }).legs, new Map(), '', new Set([DEFAULT_LLVM_KEY]), [
      slot,
    ] as never)
    expect(leg.hist.currentStep).toBe(4)
  })
})

/** A transport over `s` for its step handlers alone: everything else it is given is inert. */
const stepTransport = (s: Session, leaving?: () => boolean) =>
  createTransport({
    ...(leaving === undefined ? {} : { leaving }),
    session: s,
    draw: () => undefined,
    speed: () => 8,
    setSpeed: () => undefined,
    linkWiring: () => ({}) as LinkWiring,
    heads: () => undefined,
    pressed: () => undefined,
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
    transport.events(slot, 'a')[gesture]()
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
    const slot = new PaneSlot('tm', TM_KEY)
    const on = stepTransport(session({}, { client, legs: { [TM_KEY]: tm } })).events(slot, 'a')
    const chunk = (): void => {
      for (let i = 0; i < 256; i += 1) tm.hist.push(tmFrame(0, i, '_'), 1)
    }
    const state = (of = slot) => legControlState(client, tm, of)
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

  describe('⏭ on a view that waits to leave its run', () => {
    const waiting = (done: RecordEnd | null) => {
      const { port, client, tm, state } = setup(done)
      const slot = new PaneSlot('tm', TM_KEY)
      let leaving = true
      const on = stepTransport(session({}, { client, legs: { [TM_KEY]: tm } }), () => leaving).events(slot, 'a')
      const stay = (): void => {
        leaving = false
      }
      return {
        port,
        tm,
        on,
        stay,
        waits: () => [tm.pressedAhead.get(slot)?.button === '⏭', state(slot).running],
        state,
      }
    }

    it.each([null, 'ended', 'capped'] as const)('waits, asking for nothing, on a run that is at %s', (done) => {
      const { port, tm, on, waits, state } = waiting(done)
      const { head } = tm.hist
      on.toNewest()
      expect(waits(), 'for the view it was pressed in').toEqual([true, true])
      expect(state().running, 'and is off in another view of the run').toBe(false)
      expect({ sent: port.sent, head: tm.hist.head }).toEqual({ sent: [], head })
    })

    it('is dropped by the next step gesture, and by a second press', () => {
      const { on, waits } = waiting(null)
      for (const gesture of ['back', 'forward', 'play', 'restart', 'toNewest'] as const) {
        on.toNewest()
        expect(waits(), `before ${gesture}`).toEqual([true, true])
        on[gesture]()
        expect(waits(), `after ${gesture}`).toEqual([false, false])
      }
    })

    it('leaves ▶ and [continue] at a stop asking for nothing', () => {
      const { port, tm, on } = waiting('capped')
      tm.hist.seek(tm.hist.length - 1)
      on.forward()
      on.extend()
      expect(port.sent).toEqual([])
    })

    it('is not remembered on a view that stays where it is', () => {
      const { tm, on, stay } = waiting(null)
      stay()
      on.toNewest()
      expect(tm.pressedAhead.size).toBe(0)
    })
  })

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
 * **TWO VIEWS OF ONE RUN, EACH WITH ITS OWN STOPS**: steps 3 to 6 are a setup, `all`'s view stops on every frame and
 * `over`'s on none inside it. A press moves the run by the setting of the view it was pressed in.
 */
describe('views of one run that stop on different frames', () => {
  const setup = (recorded: number, done: RecordEnd | null = null) => {
    const frames = clock()
    vi.stubGlobal('requestAnimationFrame', frames.frame)
    const port = fakePort()
    const client = new SessionClient(port, () => undefined, noRepaint)
    const rxm = legState<RxmState>(true, 1_000_000)
    const record = (from: number, to: number): void => {
      for (let step = from; step <= to; step += 1) rxm.hist.push(frameOf({ step }), 1)
    }
    record(0, recorded)
    rxm.done = done
    const gen = client.supersede()
    port.deliver({ kind: 'frames', key: DEFAULT_RXM_KEY, leg: 'rxm', gen, epoch: 0, frames: [], done: null })
    rxm.gen = gen
    const transport = stepTransport(session({}, { client, legs: { [DEFAULT_RXM_KEY]: rxm } }))
    const view = (stops?: (frame: RxmState) => boolean) => {
      const slot = new PaneSlot('rxm')
      if (stops !== undefined) slot.setStops(stops)
      return { slot, on: transport.events(slot, 'a'), state: () => legControlState(client, rxm, slot) }
    }
    const isStop = ({ step }: RxmState): boolean => step < 3 || step > 6
    let now = 0
    /** An eighth of a second, one step at `stepTransport`'s speed, in two frames, a longer one being cut short. */
    const tick = (): void => {
      if (now === 0) frames.run(now)
      for (let i = 0; i < 2; i += 1) {
        now += 62.5
        frames.run(now)
      }
    }
    return { port, rxm, record, isStop, all: view(), over: view(isStop), tick, step: () => rxm.hist.currentStep }
  }
  afterEach(() => vi.unstubAllGlobals())

  it('▶ and ◀ move by the setting of the view pressed', () => {
    const { rxm, all, over, step } = setup(9)
    rxm.hist.seek(2)
    over.on.forward()
    expect(step()).toBe(7)
    over.on.back()
    expect(step()).toBe(2)
    all.on.forward()
    expect(step()).toBe(3)
    over.on.forward()
    expect(step(), 'from inside, the setup’s end').toBe(7)
    all.on.back()
    expect(step()).toBe(6)
    over.on.back()
    expect(step(), 'from inside, its start').toBe(2)
  })

  it('▶ at a setup half recorded waits in the view that goes over it, and steps in the other', () => {
    const { rxm, record, all, over, step } = setup(4)
    rxm.hist.seek(2)
    expect([over.state().waiting, all.state().waiting]).toEqual([true, false])
    over.on.forward()
    expect([step(), over.state().canForward, over.state().waiting, all.state().canForward]).toEqual([
      2,
      false,
      true,
      true,
    ])
    record(5, 8)
    expect(step()).toBe(7)
  })

  it('▶ at a cap inside a setup asks for more and owes the step', () => {
    const { port, rxm, record, over, step } = setup(4, 'capped')
    rxm.hist.seek(2)
    expect(over.state().continueLabel).toBe('continue')
    over.on.forward()
    expect(port.sent.map(({ kind }) => kind)).toEqual(['extend'])
    record(5, 8)
    expect(step()).toBe(7)
  })

  it('⏭ stopped inside a setup goes on to its end once that is recorded', () => {
    const { rxm, record, over, step } = setup(0)
    over.on.toNewest()
    record(1, 4)
    expect(step(), 'precondition: inside').toBe(4)
    over.on.toNewest()
    expect([rxm.running, step(), over.state().canForward]).toEqual([false, 4, false])
    record(5, 9)
    expect(step()).toBe(7)
  })

  it.each([
    ['⏭', 1],
    ['⏭, stopped again', 2],
  ] as const)('⏵ and ⏸ after %s inside a setup go on to its end once that is recorded', (_, presses) => {
    const { rxm, record, over, step } = setup(0)
    over.on.toNewest()
    record(1, 4)
    if (presses === 2) over.on.toNewest()
    over.on.play()
    over.on.play()
    expect([rxm.running, rxm.playing, step()], 'precondition: inside, at rest').toEqual([false, false, 4])
    record(5, 9)
    expect(step()).toBe(7)
  })

  it('⏭ stopped stays where it is on a stop, and in a view where every frame is one', () => {
    for (const [last, which] of [
      [2, 'over'],
      [4, 'all'],
    ] as const) {
      const views = setup(0)
      const { on } = views[which]
      on.toNewest()
      views.record(1, last)
      on.toNewest()
      views.record(last + 1, 9)
      expect(views.step()).toBe(last)
    }
  })

  it('⏭ on a run stopped at a cap inside a setup goes to the last stop before it', () => {
    const { over, all, step } = setup(5, 'capped')
    over.on.toNewest()
    expect([step(), over.state().canToNewest, over.state().continueLabel]).toEqual([2, false, 'continue'])
    all.on.toNewest()
    expect(step()).toBe(5)
    over.on.toNewest()
    expect(step(), 'and never back').toBe(5)
  })

  it('⏵ steps by the setting of the view that started it, and by a changed one at once', () => {
    const { rxm, isStop, all, over, tick, step } = setup(20)
    rxm.hist.seek(2)
    over.on.play()
    expect(rxm.playedBy).toBe(over.slot)
    tick()
    expect(step()).toBe(7)
    rxm.hist.seek(2)
    all.slot.setStops(isStop)
    over.slot.setStops(() => true)
    tick()
    expect(step()).toBe(3)
  })

  /**
   * **⏸ LEAVES NO VIEW INSIDE A SETUP IT GOES OVER**, where a play comes to be by a setting changed under it or by a view
   * of the other setting.
   */
  describe.each([
    ['in a view whose setting changed as its play was inside', 'changed'],
    ['in a view that goes over setups, of a play the other started', 'other'],
  ] as const)('⏸ %s', (_, way) => {
    const inside = (recorded: number, done: RecordEnd | null = null) => {
      const views = setup(recorded, done)
      const { rxm, over, all, isStop, tick, step } = views
      rxm.hist.seek(2)
      if (way === 'changed') over.slot.setStops(() => true)
      const { on } = way === 'changed' ? over : all
      on.play()
      tick()
      over.slot.setStops(isStop)
      expect([step(), rxm.playing], 'precondition: playing, inside').toEqual([3, true])
      over.on.play()
      return views
    }

    it('goes on to the setup’s end, where that is recorded', () => {
      const { port, rxm, step } = inside(9)
      expect([rxm.playing, step(), rxm.hist.stepOwed]).toEqual([false, 7, false])
      expect(
        port.sent.map(({ kind }) => kind),
        'and asks for nothing',
      ).toEqual([])
    })

    it('owes the step to its end, where that is still to be recorded', () => {
      const { port, rxm, record, step } = inside(4)
      expect([rxm.playing, step(), rxm.hist.stepOwed]).toEqual([false, 3, true])
      expect(port.sent.map(({ kind }) => kind)).toEqual([])
      record(5, 9)
      expect(step()).toBe(7)
    })

    it('asks for the rest and owes the step, at a cap inside the setup', () => {
      const { port, rxm, record, step } = inside(4, 'capped')
      expect([rxm.playing, step(), port.sent.map(({ kind }) => kind)]).toEqual([false, 3, ['extend']])
      record(5, 9)
      expect(step()).toBe(7)
    })
  })

  it('⏵ and ⏸ on a place inside a setup, as a link leaves the run, go on to its end', () => {
    const { rxm, over, step } = setup(9)
    rxm.hist.seek(4)
    over.on.play()
    expect(step(), 'precondition: no step taken yet').toBe(4)
    over.on.play()
    expect([rxm.playing, step()]).toEqual([false, 7])
  })

  it('⏵ inside a setup half recorded owes the step to its end as it starts, which a recompile goes by', () => {
    const { rxm, record, over, step } = setup(4)
    rxm.hist.seek(4)
    over.on.play()
    expect([rxm.playing, step(), rxm.hist.stepOwed]).toEqual([true, 4, true])
    record(5, 9)
    expect(step()).toBe(7)
  })

  it('⏸ stays where it is in a view where every frame is a stop, and on a stop, at a cap too', () => {
    for (const [which, from, done] of [
      ['all', 3, null],
      ['all', 4, 'capped'],
      ['over', 2, null],
      ['over', 2, 'capped'],
    ] as const) {
      const { port, rxm, record, step, ...views } = setup(4, done)
      rxm.hist.seek(from)
      views[which].on.play()
      views[which].on.play()
      expect([rxm.playing, step(), rxm.hist.stepOwed], `${which}, ${done}`).toEqual([false, from, false])
      expect(port.sent.map(({ kind }) => kind)).toEqual([])
      record(5, 9)
      expect(step()).toBe(from)
    }
  })

  it.each([
    ['off', 7],
    ['on', 4],
  ] as const)('a setting turned %s during ⏭ is the one its stop goes by', (to, rest) => {
    const { record, over, isStop, step } = setup(0)
    const every = () => true
    over.slot.setStops(to === 'off' ? every : isStop)
    over.on.toNewest()
    record(1, 4)
    over.slot.setStops(to === 'off' ? isStop : every)
    over.on.toNewest()
    record(5, 9)
    expect(step()).toBe(rest)
  })

  it.each([
    ['off', 4, 7],
    // THE FIRST FRAME PAST THE HEAD, one instruction on, though it was recorded before the setting changed.
    ['on', 2, 3],
  ] as const)('a setting turned %s while ▶ is owed a step is the one the step goes by', (to, from, rest) => {
    const { rxm, record, over, isStop, step } = setup(4)
    const every = () => true
    over.slot.setStops(to === 'off' ? every : isStop)
    rxm.hist.seek(from)
    over.on.forward()
    expect([step(), rxm.hist.stepOwed], 'precondition: owed').toEqual([from, true])
    over.slot.setStops(to === 'off' ? isStop : every)
    record(5, 9)
    expect(step()).toBe(rest)
  })

  it('⏵ pressed to stop a play leaves it that of the view that started it', () => {
    const { rxm, all, over } = setup(9)
    // By identity: `toEqual` takes two slots on one key for the same.
    const state = () => [rxm.playing, rxm.playedBy === over.slot, rxm.playedBy === all.slot]
    over.on.play()
    all.on.play()
    expect(state()).toEqual([false, true, false])
    all.on.play()
    expect(state()).toEqual([true, false, true])
  })
})

/**
 * **A HELD CLIF RING IS POSTED NOTHING** (hidden-recording spec §6): `⏭` pressed on it goes to its newest step, and `▶`
 * there, where `done` is `null`, owes the step and waits.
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
    clif.hold = { rewinding: false }
    const slot = new PaneSlot('clif')
    const on = stepTransport(session({}, { client, legs: { [CLIF_KEY]: clif } })).events(slot, 'a')
    const state = () => legControlState(client, clif, slot)
    return { port, client, clif, on, state }
  }

  it.each(['awaiting', 'after-compiled'] as const)(
    '⏭ during a cross-generation hold (%s) seeks locally without a wait',
    (phase) => {
      const { port, client, clif, on, state } = setup()
      clif.hist.seek(0)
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
        after: clif.pressedAhead.size,
        running: state().running,
        canToNewest: state().canToNewest,
      }).toEqual({
        sent: [],
        head: 2,
        after: 0,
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
 * **ONE START FOR EVERY RUN** (`startRun`): `⏭`'s, one that waited for its view to move, and a link's, each posted only
 * while the worker holds the leg's recording, and never on a held CLIF ring.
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
    clif.hold = { rewinding: false }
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
      const { budget, done, playing, shown, epoch, gen, total, totalCapped } = fresh
      expect(
        {
          length: fresh.hist.length,
          budget,
          done,
          playing,
          shown,
          epoch,
          gen,
          total,
          totalCapped,
          status: fresh.status,
        },
        leg,
      ).toEqual({
        length: 0,
        budget: 10,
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

/** What the worker records to is what the ring keeps, so the two change together: as the ring is emptied. */
describe("a leg's budget", () => {
  /** How many of five more frames of a byte each `hist` keeps, following. */
  const kept = ({ hist }: LegState<TmState>): number => {
    hist.follow(true)
    for (let step = 0; step < 5; step += 1) hist.push(tmFrame(0, step, '_'), 1)
    return hist.length
  }

  it.each([
    ['a reset', (s: Session) => resetLegs(s.legs, new Map())],
    ['a rewind', (s: Session) => rewindLeg(s.leg(TM_KEY))],
  ])('goes to the ring as %s empties it, and not before', (_, empty) => {
    const s = session({ tm: [0, 1, 2] })
    const tm = s.leg<'tm'>(TM_KEY)
    tm.budget = 2
    expect(kept(tm), 'before').toBe(8)
    empty(s)
    expect(kept(tm), 'two frames, and the newest').toBe(3)
  })

  it('does not go to a ring held across a reset, which still has its rows', () => {
    const s = session()
    const clif = s.leg<'clif'>(CLIF_KEY)
    for (let step = 0; step < 5; step += 1) clif.hist.push({ ...FACT_95, step }, 1)
    clif.budget = 2
    resetLegs(s.legs, new Map(), '', new Set([CLIF_KEY]))
    clif.hist.follow(true)
    clif.hist.push({ ...FACT_95, step: 5 }, 1)
    expect(clif.hist.length).toBe(6)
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
   * **A REWIND ENDS `⏭`'S RUN AND A HELD CLIF LEG'S HOLD**: the worker records the leg from step 0 under the new epoch,
   * and the recording the hold waited for is gone with the old one. A `⏭` that waits is for the run its view goes to.
   */
  it('ends a run and a hold, and leaves a waiting ⏭', () => {
    const tm = legState<TmState>(true, 1_000_000)
    tm.running = true
    tm.pressedAhead.set(new PaneSlot('tm'), { button: '⏭', nth: 1 })
    rewindLeg(tm)
    expect([tm.running, tm.pressedAhead.size]).toEqual([false, 1])

    const clif = legState<ClifState>(true, 1_000_000)
    clif.hist.push(FACT_95, 1)
    clif.hold = { rewinding: false }
    rewindLeg(clif)
    expect(clif.hold).toBeUndefined()
  })

  /**
   * **A REWOUND LEG IS RECORDING FROM STEP 0 UNTIL ITS FIRST FRAMES COME**, where an empty ring with no rewind behind
   * it is a leg nothing has run.
   */
  it('reads as recording from step 0 with its ring empty, where an empty leg at epoch 0 reads not run', () => {
    const source = session({ tm: [0, 1, 2] })
    const unrun = session({ tm: [] })
    const slot = new PaneSlot('tm')
    const tm = source.leg<'tm'>(TM_KEY)
    tm.done = 'ended'
    tm.total = 5_000_000
    tm.totalCapped = true

    rewindLeg(tm)

    const c = legControlState(source.client, tm, slot)
    expect({ rewinding: c.rewinding, waiting: c.waiting, stepText: c.stepText }).toEqual({
      rewinding: true,
      waiting: false,
      stepText: 'step 0 of 5,000,000+ …',
    })
    expect(legControlState(unrun.client, unrun.leg<'tm'>(TM_KEY), slot).stepText).toBe('not run')
  })
})

/**
 * **A LEG'S RUN LENGTH IS ITS COMPILE'S**: a rewind, which records the same run again, keeps it, and only a compile's
 * reset clears it, before the `compiled` arm sets the new one.
 */
describe("a leg's `total` and `totalCapped`", () => {
  const known = <T>(): LegState<T> => {
    const leg = legState<T>(true, 1_000_000)
    leg.total = 5_000_000
    leg.totalCapped = true
    return leg
  }
  const of = (leg: LegState<unknown>) => ({ total: leg.total, totalCapped: leg.totalCapped })

  it('`rewindLeg` keeps them', () => {
    const tm = known<TmState>()

    rewindLeg(tm)

    expect(of(tm)).toEqual({ total: 5_000_000, totalCapped: true })
  })

  it('`resetLegs` clears them', () => {
    const tm = known<TmState>()

    resetLegs(session({}, { legs: { [TM_KEY]: tm } }).legs, new Map([[TM_KEY, { available: true, reason: '' }]]))

    expect(of(tm)).toEqual({ total: null, totalCapped: false })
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
  const setup = (branch: 'evicted' | 'kept' | 'awaiting' | 'unparsed', leaving = false) => {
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
    const transport = stepTransport(session({}, { client, legs: { [TM_KEY]: tm } }), () => leaving)
    return { port, client, tm, restart: transport.events(new PaneSlot('tm', TM_KEY), 'a').restart }
  }

  it('rewinds the leg when step 0 was dropped and its frames are the generation the worker holds', () => {
    const { port, tm, restart } = setup('evicted')
    expect(tm.hist.evicted, 'precondition: the ring dropped step 0').toBe(true)

    restart()

    expect(port.sent).toEqual([{ kind: 'rewind', gen: 1, key: TM_KEY, epoch: 1 }])
    expect({ epoch: tm.epoch, length: tm.hist.length, done: tm.done }).toEqual({ epoch: 1, length: 0, done: null })
  })

  it('goes to the oldest step kept and posts nothing on a run the view is leaving', () => {
    const { port, tm, restart } = setup('evicted', true)
    expect(tm.hist.head, 'precondition: past it').toBeGreaterThan(0)

    restart()

    expect({ sent: port.sent, head: tm.hist.head }).toEqual({ sent: [], head: 0 })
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

describe('linkedRowClick during a hold', () => {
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

      const key = defaultLegKey(legKey)
      const clicked: Clicked = { leaf: 'a', from: key }
      const linkInstrCalls: Array<[number | null, string, Clicked]> = []
      const linkWiring = {
        linkInstr: (pc: number | null, origin: string, from: Clicked) => {
          linkInstrCalls.push([pc, origin, from])
        },
      } as unknown as LinkWiring

      const transport = createTransport({
        session: s,
        draw: () => undefined,
        speed: () => 8,
        setSpeed: () => undefined,
        linkWiring: () => linkWiring,
        heads: () => undefined,
        pressed: () => undefined,
      })

      const events = transport.events(new PaneSlot(legKey), 'a')
      const holdLeg = () => {
        leg.hold = { rewinding: false }
      }

      // Unheld pane calls linkWiring.linkInstr.
      events.linkInstr?.(3)
      expect(linkInstrCalls).toEqual([[3, legKey, clicked]])

      // A leg held at the client's generation still calls linkWiring.linkInstr.
      holdLeg()
      events.linkInstr?.(4)
      expect(linkInstrCalls).toEqual([
        [3, legKey, clicked],
        [4, legKey, clicked],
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
        [3, legKey, clicked],
        [4, legKey, clicked],
      ])

      // Once hold clears and leg advances to client.gen, clicks work again.
      delete leg.hold
      leg.gen = gen2
      events.linkInstr?.(6)
      expect(linkInstrCalls).toEqual([
        [3, legKey, clicked],
        [4, legKey, clicked],
        [6, legKey, clicked],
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
