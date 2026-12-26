import { beforeEach, describe, expect, it, type Mock, vi } from 'vitest'
import { DEFAULT_RXM_KEY, defaultAsmKey, defaultClifKey, LAMBDA_KEY } from '../../src/flag-keys'
import { History } from '../../src/history'
import type { Leg, RecordEnd, RunReply } from '../../src/protocol'
import { defaultLegKey, type LegState, rewindLeg } from '../../src/sessions'
import { LinkPositions, type PositionsDeps, type Short, shortNotice, viewedShorts } from '../../src/share-positions'

/**
 * A link's positions against the replies a session worker sends (Plan 7 part 6a spec §5.4, hidden-recording spec
 * §5.6): held until the link's compile says which legs exist, applied as the frames reach them, run to after the run's
 * `result` one leg at a time, and clamped where the run ends or meets its step cap, every leg stopped short so far
 * named in one notice. Each leg is a real `History`, a frame a byte against a budget of `RING - 1` bytes, so a ring
 * holds `RING` steps — the frames before its newest fit its budget — and drops its oldest past them. **`run` DOES TO
 * THE LEG WHAT `main.ts`'S DOES**: it sets `running` and the ring following, as ⏭'s press does.
 */

const RING = 5
const GEN = 1

let legs: Record<Leg, LegState<number>>
let run: Mock<PositionsDeps['run']>
let short: Mock<PositionsDeps['short']>
let draw: Mock<PositionsDeps['draw']>
let awaiting: boolean
let positions: LinkPositions

beforeEach(() => {
  const leg = (): LegState<number> => ({
    hist: new History<number>(RING - 1),
    budget: RING - 1,
    status: { available: true, reason: '' },
    done: null,
    playing: false,
    shown: false,
    epoch: 0,
    gen: 0,
    running: false,
    total: null,
    totalCapped: false,
  })
  legs = { lambda: leg(), rxm: leg(), tm: leg(), clif: leg(), asm: leg() }
  awaiting = false
  run = vi.fn((l: Leg) => {
    legs[l].running = true
    legs[l].hist.follow(true)
  })
  short = vi.fn()
  draw = vi.fn()
  positions = new LinkPositions({
    keyOf: defaultLegKey,
    legOf: (l) => legs[l],
    run,
    awaitingRun: () => awaiting,
    short,
    draw,
  })
})

/** The link's compile, with `declined` legs unavailable. */
const compiled = (declined: readonly Leg[] = [], gen = GEN): RunReply =>
  ({
    kind: 'compiled',
    gen,
    statuses: {
      [LAMBDA_KEY]: { available: !declined.includes('lambda'), reason: '' },
      [DEFAULT_RXM_KEY]: { available: !declined.includes('rxm'), reason: '' },
      [defaultLegKey('tm')]: { available: !declined.includes('tm'), reason: '' },
      [defaultClifKey('as-built')]: { available: !declined.includes('clif'), reason: '' },
      [defaultAsmKey({ emitter: 'clif', target: 'x86-64', listing: 'as-built' })]: {
        available: !declined.includes('asm'),
        reason: '',
      },
    },
    capped: { [defaultLegKey('tm')]: false, [DEFAULT_RXM_KEY]: false },
  }) as unknown as RunReply

/**
 * Frames for steps `from` to `to` on `leg`, taken in as `replies.ts` takes them, an end ending the leg's run, then
 * heard; `done` as the reply says.
 */
function record(leg: Leg, from: number, to: number, done: RecordEnd | null, gen = GEN): void {
  const state = legs[leg]
  for (let step = from; step <= to; step++) state.hist.push(step, 1)
  state.done = done
  if (state.running && done !== null) {
    state.running = false
    state.hist.follow(false)
  }
  positions.onReply({ kind: 'frames', key: defaultLegKey(leg), leg, gen, frames: [], done } as unknown as RunReply)
}

const result = (gen = GEN): void => positions.onReply({ kind: 'result', gen } as unknown as RunReply)

/**
 * A link's CLIF position of step 1000, the leg run to it at the CLIF pass's `result`, after the stepper's first frames:
 * the start of each case that hides, holds or throws under that run.
 */
function runClifToLink(): void {
  positions.hold(GEN, { clif: 1000 })
  positions.onReply(compiled())
  record('lambda', 0, 4, null)
  result()
  record('clif', 0, 4, null)
  result()
  expect(run.mock.calls, 'precondition: the CLIF leg runs').toEqual([['clif', 1000]])
}

/** A step gesture on `leg`, as `transport.ts` takes one: the leg taken from its link, and its run ended. */
function gesture(leg: Leg): void {
  delete legs[leg].pending
  legs[leg].running = false
  legs[leg].hist.follow(false)
}

describe('LinkPositions', () => {
  it("gives each available leg its position once the link's compile says which exist, a declined leg's dropped", () => {
    positions.hold(GEN, { lambda: 3, tm: 2 })
    expect(legs.lambda.pending).toBeUndefined()
    positions.onReply(compiled(['tm']))
    expect(legs.lambda.pending).toBe(3)
    expect(legs.tm.pending).toBeUndefined()
    expect(legs.rxm.pending).toBeUndefined()
    expect(short).not.toHaveBeenCalled()
  })

  it("holds no position of step 0, which the link's `compiled` reply has put in the leg's ring", () => {
    positions.hold(GEN, { lambda: 0, tm: 2 })
    positions.onReply(compiled())
    expect(legs.lambda.pending).toBeUndefined()
    expect(legs.tm.pending).toBe(2)
  })

  it('seeks to the position once the frames hold it, mid-recording, and later frames leave it there', () => {
    positions.hold(GEN, { lambda: 3 })
    positions.onReply(compiled())
    record('lambda', 0, 1, null)
    expect(legs.lambda.hist.currentStep).toBe(0)
    expect(legs.lambda.pending).toBe(3)
    // THE POSITION IS THE NEWEST FRAME OF A RECORDING STILL GOING.
    record('lambda', 2, 3, null)
    expect(legs.lambda.hist.currentStep).toBe(3)
    expect(legs.lambda.pending).toBeUndefined()
    expect(draw).toHaveBeenCalledTimes(1)
    record('lambda', 4, 4, null)
    expect(legs.lambda.hist.currentStep).toBe(3)
    record('lambda', 5, 6, 'ended')
    expect(legs.lambda.hist.currentStep).toBe(3)
    expect(short).not.toHaveBeenCalled()
  })

  it('seeks to a position that is the newest frame of a first fill, and runs nothing for it', () => {
    positions.hold(GEN, { lambda: 4 })
    positions.onReply(compiled())
    record('lambda', 0, 4, null)
    expect(legs.lambda.hist.currentStep).toBe(4)
    expect(legs.lambda.pending).toBeUndefined()
    result()
    expect(run).not.toHaveBeenCalled()
  })

  it('lands a position the ring has already dropped on its oldest kept step', () => {
    positions.hold(GEN, { lambda: 1 })
    positions.onReply(compiled())
    // FOLLOWING, so that the frames drop the position's step: a ring keeps the frame under a head that stands still.
    legs.lambda.hist.follow(true)
    record('lambda', 0, 7, 'ended')
    expect(legs.lambda.hist.oldestStep).toBe(3)
    expect(legs.lambda.hist.currentStep).toBe(3)
  })

  it('clamps a position past a run that ended to its last step, and says so', () => {
    positions.hold(GEN, { lambda: 9 })
    positions.onReply(compiled())
    record('lambda', 0, 2, 'ended')
    expect(legs.lambda.hist.currentStep).toBe(2)
    expect(legs.lambda.pending).toBeUndefined()
    expect(short).toHaveBeenCalledWith([{ leg: 'lambda', wanted: 9, shown: 2, why: 'ended' }])
    result()
    expect(run).not.toHaveBeenCalled()
  })

  /** **THE NOTICE SAYS WHAT THE STEP LINE SAYS**: a λ run the memory limit stopped grew past it, and did not end. */
  it('clamps a λ position past where the memory limit stopped the run, and says the step is past the memory limit', () => {
    positions.hold(GEN, { lambda: 9 })
    positions.onReply(compiled())
    record('lambda', 0, 2, 'memory-limit')
    expect(legs.lambda.hist.currentStep).toBe(2)
    expect(short).toHaveBeenCalledWith([{ leg: 'lambda', wanted: 9, shown: 2, why: 'memory-limit' }])
    expect(shortNotice(short.mock.lastCall?.[0] ?? [])).toBe(
      "the link's λ step 9 is past the memory limit — showing step 2",
    )
  })

  /**
   * **THE NOTICE SAYS WHAT THE STEP LINE SAYS, AT EVERY STOP A STEP CAP CANNOT LIFT**: a λ run its depth limit stopped,
   * an rxm or clif run a full stack, heap or saved-frames cap stopped, and an asm run a full stack or heap cap stopped,
   * each name the stop rather than the end.
   */
  it.each<[Leg, RecordEnd, string]>([
    ['lambda', 'depth-refused', "λ step 9 is past the reducer's depth limit"],
    ['rxm', 'stack-full', "rxm step 9 is past the call stack's cap"],
    ['rxm', 'heap-full', "rxm step 9 is past the heap's cap"],
    ['rxm', 'memory-full', "rxm step 9 is past the saved call frames' cap"],
    ['clif', 'stack-full', "clif step 9 is past the call stack's cap"],
    ['asm', 'stack-full', "asm step 9 is past the call stack's cap"],
  ])('clamps a %s position where its run stopped at %s, and names that stop', (leg, done, said) => {
    positions.hold(GEN, { [leg]: 9 })
    positions.onReply(compiled())
    record(leg, 0, 2, done)
    expect(legs[leg].hist.currentStep).toBe(2)
    expect(short).toHaveBeenCalledWith([{ leg, wanted: 9, shown: 2, why: done }])
    expect(shortNotice(short.mock.lastCall?.[0] ?? [])).toBe(`the link's ${said} — showing step 2`)
  })

  it("is reached by a run to it, not before the run's result", () => {
    positions.hold(GEN, { lambda: 7 })
    positions.onReply(compiled())
    record('lambda', 0, 4, null)
    expect(run).not.toHaveBeenCalled()
    result()
    expect(run.mock.calls).toEqual([['lambda', 7]])
    record('lambda', 5, 6, null)
    expect(legs.lambda.hist.currentStep, 'the run followed').toBe(6)
    record('lambda', 7, 7, null)
    expect(legs.lambda.hist.currentStep).toBe(7)
    expect(legs.lambda.pending).toBeUndefined()
    expect(legs.lambda.running, 'the run over at its step').toBe(false)
    record('lambda', 8, 9, null)
    expect(legs.lambda.hist.currentStep, 'followed no further').toBe(7)
    result()
    expect(run).toHaveBeenCalledTimes(1)
    expect(short).not.toHaveBeenCalled()
  })

  /**
   * **THE NEXT LEG RUNS WHEN THE ONE BEFORE IT REACHES ITS STEP**, which posts no `result`, as well as at a `result`.
   * The CLIF pass records after the run's `result` and posts one of its own, which comes here while λ runs.
   */
  it('runs one leg at a time, λ, rxm, TM, clif, asm', () => {
    positions.hold(GEN, { lambda: 7, rxm: 7, tm: 7, clif: 7, asm: 7 })
    positions.onReply(compiled())
    record('lambda', 0, 4, null)
    record('rxm', 0, 4, null)
    record('tm', 0, 4, null)
    result()
    expect(run.mock.calls).toEqual([['lambda', 7]])
    record('clif', 0, 4, null)
    record('asm', 0, 4, null)
    result()
    expect(run.mock.calls, "at the CLIF pass's result, while λ runs").toEqual([['lambda', 7]])
    record('lambda', 5, 7, null)
    expect(run.mock.calls).toEqual([
      ['lambda', 7],
      ['rxm', 7],
    ])
    record('rxm', 5, 7, null)
    expect(run.mock.calls).toEqual([
      ['lambda', 7],
      ['rxm', 7],
      ['tm', 7],
    ])
    record('tm', 5, 7, null)
    expect(run.mock.calls).toEqual([
      ['lambda', 7],
      ['rxm', 7],
      ['tm', 7],
      ['clif', 7],
    ])
    record('clif', 5, 7, null)
    expect(run.mock.calls).toEqual([
      ['lambda', 7],
      ['rxm', 7],
      ['tm', 7],
      ['clif', 7],
      ['asm', 7],
    ])
    record('asm', 5, 7, null)
    expect(legs.asm.hist.currentStep).toBe(7)
    expect(legs.asm.running).toBe(false)
  })

  it('drops an asm position when asm-listing is not executable (arm64 or declined)', () => {
    positions.hold(GEN, { asm: 12 })
    positions.onReply(compiled())
    expect(legs.asm.pending).toBe(12)
    positions.onReply({
      kind: 'asm-listing',
      key: defaultLegKey('asm'),
      gen: GEN,
      epoch: 1,
      listing: null,
      executable: false,
    } as unknown as RunReply)
    expect(legs.asm.pending, 'another epoch').toBe(12)
    positions.onReply({
      kind: 'asm-listing',
      key: defaultLegKey('asm'),
      gen: GEN,
      epoch: 0,
      listing: null,
      executable: false,
    } as unknown as RunReply)
    expect(legs.asm.pending).toBeUndefined()
    result()
    expect(run).not.toHaveBeenCalled()
  })

  /**
   * **THE CLIF STEPPER IS BUILT AFTER THE RUN'S `result`**, and the frames in the leg's ring are what say it exists:
   * the run's `result` comes with the ring empty, and the leg's frames alone run nothing before a `result` follows.
   */
  it('runs a CLIF position on the first result once the stepper exists', () => {
    positions.hold(GEN, { clif: 7 })
    positions.onReply(compiled())
    record('lambda', 0, 4, null)
    result()
    expect(run, "at the run's result, the CLIF ring empty").not.toHaveBeenCalled()
    record('clif', 0, 4, null)
    expect(run, "on the CLIF frames, before the CLIF pass's result").not.toHaveBeenCalled()
    result()
    expect(run.mock.calls).toEqual([['clif', 7]])
  })

  /**
   * **A CLIF LEG THAT STARTS OVER WITH ITS POSITION PENDING HAS NO STEPPER TO RUN**, whatever `result` came for the one
   * before: it runs at a `result` after its new frames. **THIS PINS `LinkPositions`' CLIF EPOCH CHECK ALONE**, on a leg
   * emptied here by hand; that a view hidden and shown again brings one with the step pending is `view-legs.test.ts`'s.
   */
  it('runs a CLIF position again, on a leg started over, only at a result after its new frames', () => {
    runClifToLink()
    rewindLeg(legs.clif)
    result()
    expect(run.mock.calls, 'while the ring is empty').toEqual([['clif', 1000]])
    legs.clif.epoch += 1
    legs.clif.clifHold = { rewinding: false }
    positions.onReply({ kind: 'clif-listing', gen: GEN } as unknown as RunReply)
    expect(run.mock.calls, 'while held').toEqual([['clif', 1000]])
    delete legs.clif.clifHold
    record('clif', 0, 4, null)
    expect(run.mock.calls, "before the new stepper's result").toEqual([['clif', 1000]])
    result()
    expect(run.mock.calls).toEqual([
      ['clif', 1000],
      ['clif', 1000],
    ])
  })

  /**
   * **A HELD CLIF RING KEEPS THE FRAMES IT HAD** under the epoch of the recording it waits for (`ClifHold`), so a
   * `result` during the hold says nothing of a stepper for that epoch: the leg runs at a `result` after the new frames.
   * **THIS PINS `LinkPositions`' CLIF EPOCH CHECK ALONE**, the epoch a `result` marks only while the ring has frames and
   * the leg is not held.
   */
  it('runs a CLIF position after a hold only at a result after the new frames', () => {
    runClifToLink()
    legs.clif.running = false
    legs.clif.hist.follow(false)
    legs.clif.epoch += 1
    legs.clif.clifHold = { rewinding: false }
    result()
    expect(run.mock.calls, 'while held').toEqual([['clif', 1000]])
    // AS `replies.ts`'S `takeHeld` TAKES THE HOLD'S FIRST FRAMES.
    delete legs.clif.clifHold
    legs.clif.hist.clear()
    record('clif', 0, 4, null)
    expect(run.mock.calls, "before the new stepper's result").toEqual([['clif', 1000]])
    result()
    expect(run.mock.calls).toEqual([
      ['clif', 1000],
      ['clif', 1000],
    ])
  })

  /**
   * **A CLIF STEPPER THAT THROWS IS DROPPED, AND THE LEG'S VIEW SAYS WHY**: its position, which nothing can run to now,
   * goes with no notice, as a declined leg's does. Kept, every later reply would run the leg again, which the worker
   * answers with nothing, and the leg would read as running for good.
   */
  it('drops a CLIF position when its stepper throws, and runs the leg no more', () => {
    runClifToLink()
    const threw = (epoch: number): RunReply => ({
      kind: 'clif-listing',
      key: 'clif:0:none',
      gen: GEN,
      epoch,
      listing: null,
      error: 'threw',
    })
    positions.onReply(threw(1))
    expect(legs.clif.pending, 'a reason of another epoch').toBe(1000)
    // AS `replies.ts` TAKES IT IN: no `done` comes for the run.
    legs.clif.running = false
    legs.clif.hist.follow(false)
    positions.onReply(threw(0))
    expect(legs.clif.pending).toBeUndefined()
    result()
    expect(run).toHaveBeenCalledTimes(1)
    expect(legs.clif.running).toBe(false)
    expect(short).not.toHaveBeenCalled()
  })

  it.each([
    ['clif', 'clif:0:speed'],
    ['asm', 'asm:0:speed:x86-64'],
  ] as const)('hears only of its own %s run, not of another the page holds', (leg, other) => {
    positions.hold(GEN, { [leg]: 1000 })
    const reply = compiled([leg]) as Extract<RunReply, { kind: 'compiled' }>
    const statuses = { ...reply.statuses, [other]: { available: true, reason: '' } }
    positions.onReply({ ...reply, statuses } as unknown as RunReply)
    expect(legs[leg].pending, 'the other one can run, and this one cannot').toBeUndefined()

    positions.hold(GEN, { [leg]: 1000 })
    positions.onReply(compiled())
    const none = { gen: GEN, epoch: 0, listing: null, executable: false, error: 'threw' }
    positions.onReply({ kind: `${leg}-listing`, key: other, ...none } as unknown as RunReply)
    expect(legs[leg].pending, 'the other one has no listing').toBe(1000)
    positions.onReply({ kind: `${leg}-listing`, key: defaultLegKey(leg), ...none } as unknown as RunReply)
    expect(legs[leg].pending).toBeUndefined()
  })

  it('stops a position past the step cap at the cap, says so, and runs the next leg', () => {
    positions.hold(GEN, { rxm: 1000, tm: 9 })
    positions.onReply(compiled())
    record('rxm', 0, 4, null)
    record('tm', 0, 4, null)
    result()
    expect(run.mock.calls, 'precondition: rxm runs').toEqual([['rxm', 1000]])
    record('rxm', 5, 8, 'capped')
    expect(legs.rxm.hist.currentStep).toBe(8)
    expect(legs.rxm.pending).toBeUndefined()
    expect(short).toHaveBeenCalledWith([{ leg: 'rxm', wanted: 1000, shown: 8, why: 'capped' }])
    expect(run.mock.calls).toEqual([
      ['rxm', 1000],
      ['tm', 9],
    ])
  })

  /**
   * **A STOPPED RUN POSTS NO `done` AND NO `result`**: the leg follows its head again, and its frames are what hand the
   * link on.
   */
  it('hands the link on when a gesture takes the running leg', () => {
    positions.hold(GEN, { lambda: 1000, tm: 1000 })
    positions.onReply(compiled())
    record('lambda', 0, 4, null)
    record('tm', 0, 4, null)
    result()
    expect(run.mock.calls, 'precondition: λ runs').toEqual([['lambda', 1000]])
    gesture('lambda')
    record('lambda', 5, 6, null)
    expect(run.mock.calls).toEqual([
      ['lambda', 1000],
      ['tm', 1000],
    ])
  })

  /** **A REWIND POSTS NO `done` AND NO `result`**: the rewound fill's frames hand the link on. */
  it('hands the link on when ↺ rewinds the running leg', () => {
    positions.hold(GEN, { lambda: 1000, tm: 1000 })
    positions.onReply(compiled())
    record('lambda', 0, 4, null)
    record('tm', 0, 4, null)
    result()
    expect(run.mock.calls, 'precondition: λ runs').toEqual([['lambda', 1000]])
    delete legs.lambda.pending
    rewindLeg(legs.lambda)
    record('lambda', 0, 2, null)
    expect(run.mock.calls).toEqual([
      ['lambda', 1000],
      ['tm', 1000],
    ])
  })

  it('runs nothing while the program session awaits a run', () => {
    positions.hold(GEN, { lambda: 7 })
    positions.onReply(compiled())
    record('lambda', 0, 4, null)
    awaiting = true
    result()
    expect(run).not.toHaveBeenCalled()
  })

  it('drops every position at a reply of another generation, whether held or pending', () => {
    positions.hold(GEN, { lambda: 3 })
    positions.onReply(compiled([], GEN + 1))
    expect(legs.lambda.pending).toBeUndefined()
    positions.hold(GEN, { lambda: 3 })
    positions.onReply(compiled())
    record('lambda', 0, 1, null, GEN + 1)
    expect(legs.lambda.pending).toBeUndefined()
    record('lambda', 2, 4, null)
    // WHERE THE RUN OPENED, NOT THE DROPPED POSITION'S STEP 3.
    expect(legs.lambda.hist.currentStep).toBe(0)
  })

  it('drops every position when the compile answers with no run, or the worker fails', () => {
    for (const kind of ['no-session', 'worker-error'] as const) {
      positions.hold(GEN, { rxm: 3 })
      positions.onReply(compiled())
      expect(legs.rxm.pending).toBe(3)
      positions.onReply({ kind, gen: GEN } as unknown as RunReply)
      expect(legs.rxm.pending, kind).toBeUndefined()
    }
  })

  it("drops an earlier link's pending positions when a new link's are held", () => {
    positions.hold(GEN, { lambda: 3, rxm: 3 })
    positions.onReply(compiled())
    positions.hold(GEN + 1, { tm: 2 })
    expect([legs.lambda.pending, legs.rxm.pending]).toEqual([undefined, undefined])
    positions.onReply(compiled([], GEN + 1))
    expect(legs.tm.pending).toBe(2)
  })

  it("forgets one leg's held position, which the link's compile then gives no leg, and keeps the others", () => {
    positions.hold(GEN, { lambda: 3, clif: 2 })
    positions.forget('clif')
    expect(positions.pendingFor(GEN)).toEqual({ lambda: 3 })
    positions.onReply(compiled())
    expect(legs.clif.pending).toBeUndefined()
    expect(legs.lambda.pending).toBe(3)
  })

  it("forgets one leg's pending position and keeps the others", () => {
    positions.hold(GEN, { lambda: 3, clif: 2 })
    positions.onReply(compiled())
    expect(legs.clif.pending, 'precondition: the position is pending on its leg').toBe(2)
    positions.forget('clif')
    expect(legs.clif.pending).toBeUndefined()
    expect(legs.lambda.pending).toBe(3)
    expect(positions.pendingFor(GEN)).toEqual({ lambda: 3 })
  })

  /**
   * **AN OPEN'S CLAMPS SHARE ONE NOTICE** (spec §5.4's note of 2026-10-01): each leg stopped short is said with every
   * one before it in the same open, so a later clamp's notice does not take an earlier one's off the line unsaid.
   */
  it('names every leg stopped short so far, the earlier with the later', () => {
    positions.hold(GEN, { lambda: 9, rxm: 9 })
    positions.onReply(compiled())
    record('lambda', 0, 2, 'ended')
    expect(short).toHaveBeenLastCalledWith([{ leg: 'lambda', wanted: 9, shown: 2, why: 'ended' }])
    record('rxm', 0, 3, 'ended')
    expect(short).toHaveBeenCalledTimes(2)
    expect(short).toHaveBeenLastCalledWith([
      { leg: 'lambda', wanted: 9, shown: 2, why: 'ended' },
      { leg: 'rxm', wanted: 9, shown: 3, why: 'ended' },
    ])
  })

  it('names a leg past the step cap with one whose run ended', () => {
    positions.hold(GEN, { rxm: 9, tm: 1000 })
    positions.onReply(compiled())
    record('rxm', 0, 3, 'ended')
    record('tm', 0, 4, null)
    result()
    record('tm', 5, 8, 'capped')
    expect(short).toHaveBeenCalledTimes(2)
    expect(short).toHaveBeenLastCalledWith([
      { leg: 'rxm', wanted: 9, shown: 3, why: 'ended' },
      { leg: 'tm', wanted: 1000, shown: 8, why: 'capped' },
    ])
  })

  it('names only the legs of the latest open', () => {
    positions.hold(GEN, { lambda: 9 })
    positions.onReply(compiled())
    record('lambda', 0, 2, 'ended')
    positions.hold(GEN + 1, { rxm: 9 })
    positions.onReply(compiled([], GEN + 1))
    record('rxm', 0, 3, 'ended', GEN + 1)
    expect(short).toHaveBeenLastCalledWith([{ leg: 'rxm', wanted: 9, shown: 3, why: 'ended' }])
  })

  /**
   * **WHAT A SHARE CARRIES FOR A LEG STILL GOING TO ITS LINK'S STEP** (spec §5.1's note of 2026-10-01): that step,
   * held while the link's compile runs and pending on its leg after, for the compile that generation names; none for
   * any other, whose program is not the link's.
   */
  it("answers the positions not yet reached for the link's compile, held or pending", () => {
    positions.hold(GEN, { lambda: 3, tm: 2 })
    expect(positions.pendingFor(GEN)).toEqual({ lambda: 3, tm: 2 })
    positions.onReply(compiled(['tm']))
    expect(positions.pendingFor(GEN)).toEqual({ lambda: 3 })
    record('lambda', 0, 4, null)
    expect(legs.lambda.pending).toBeUndefined()
    expect(positions.pendingFor(GEN)).toEqual({})
  })

  it('answers none for another compile, or with no link held', () => {
    expect(positions.pendingFor(GEN)).toEqual({})
    positions.hold(GEN, { lambda: 3 })
    expect(positions.pendingFor(GEN + 1)).toEqual({})
    positions.onReply(compiled())
    expect(legs.lambda.pending).toBe(3)
    expect(positions.pendingFor(GEN + 1)).toEqual({})
  })

  it('hears nothing with no link held, and nothing from a λ tree', () => {
    record('lambda', 0, 4, null)
    result()
    expect(run).not.toHaveBeenCalled()
    positions.hold(GEN, { lambda: 3 })
    positions.onReply({ kind: 'lambda-tree', gen: GEN + 1 } as unknown as RunReply)
    positions.onReply(compiled())
    expect(legs.lambda.pending).toBe(3)
  })
})

/**
 * **WHICH LEGS STOPPED SHORT THE NOTICE NAMES**: those a view on the page binds, an llvm view binding the rxm leg, so
 * a link whose rxm position is cut short says so with only an llvm view open, and a leg no view shows is left out.
 */
describe('viewedShorts', () => {
  const rxm: Short = { leg: 'rxm', wanted: 500, shown: 84, why: 'ended' }
  const tm: Short = { leg: 'tm', wanted: 9000, shown: 2870, why: 'ended' }

  it("names rxm's cut-short position for an llvm view alone, which draws the rxm run", () => {
    expect(viewedShorts([rxm, tm], ['source', 'llvm'])).toEqual([rxm])
  })

  it('names each leg a view shows, once for an rxm and an llvm view, and leaves out a leg no view shows', () => {
    expect(viewedShorts([rxm, tm], ['source', 'rxm', 'tm'])).toEqual([rxm, tm])
    expect(viewedShorts([rxm, tm], ['source', 'clif'])).toEqual([])
    expect(viewedShorts([rxm], ['source', 'rxm', 'llvm'])).toEqual([rxm])
  })
})

/**
 * **WHAT THE OPEN'S NOTICE SAYS ABOUT THE LEGS STOPPED SHORT** (spec §5.4's note of 2026-10-01): one leg in the words
 * it had before the note; several with the same reason in one clause; mixed reasons in a clause each, the first leg's
 * first. Legs go in `LEGS`' order, whatever order they stopped in.
 */
describe('shortNotice', () => {
  const ended = (leg: Short['leg'], wanted: number, shown: number): Short => ({ leg, wanted, shown, why: 'ended' })
  const capped = (leg: Short['leg'], wanted: number, shown: number): Short => ({ leg, wanted, shown, why: 'capped' })

  it('says one leg past the end of its run, and the step it shows', () => {
    expect(shortNotice([ended('lambda', 5000, 951)])).toBe(
      "the link's λ step 5,000 is past the end of this run — showing step 951",
    )
  })

  it('says one leg past the step cap, and the step it shows', () => {
    expect(shortNotice([capped('tm', 9000000, 5000000)])).toBe(
      "the link's TM step 9,000,000 is past the step cap — showing step 5,000,000",
    )
  })

  it('says two legs with the same reason in one clause, each with the step it shows', () => {
    expect(shortNotice([ended('rxm', 100, 5), ended('lambda', 100, 7)])).toBe(
      "the link's λ step 100 and rxm step 100 are past the end of this run — showing λ step 7 and rxm step 5",
    )
  })

  it('says three legs with the same reason in one clause', () => {
    expect(shortNotice([ended('lambda', 100, 7), ended('rxm', 100, 5), ended('tm', 9000, 2870)])).toBe(
      "the link's λ step 100, rxm step 100 and TM step 9,000 are past the end of this run — " +
        'showing λ step 7, rxm step 5 and TM step 2,870',
    )
  })

  it('says mixed reasons in a clause each', () => {
    expect(shortNotice([capped('tm', 9000000, 5000000), ended('rxm', 500, 84)])).toBe(
      "the link's rxm step 500 is past the end of this run — showing step 84; " +
        'its TM step 9,000,000 is past the step cap — showing step 5,000,000',
    )
  })

  it('says a depth refusal and a full cap each by its stop, in a clause each', () => {
    expect(
      shortNotice([
        { leg: 'rxm', wanted: 2000000, shown: 99812, why: 'stack-full' },
        { leg: 'lambda', wanted: 500, shown: 84, why: 'depth-refused' },
      ]),
    ).toBe(
      "the link's λ step 500 is past the reducer's depth limit — showing step 84; " +
        "its rxm step 2,000,000 is past the call stack's cap — showing step 99,812",
    )
  })

  it('says mixed reasons for three legs, two of them sharing one', () => {
    expect(
      shortNotice([capped('tm', 9000000, 5000000), ended('lambda', 500, 84), capped('rxm', 2000000, 1500000)]),
    ).toBe(
      "the link's λ step 500 is past the end of this run — showing step 84; its rxm step 2,000,000 and TM step " +
        '9,000,000 are past the step cap — showing rxm step 1,500,000 and TM step 5,000,000',
    )
  })
})
