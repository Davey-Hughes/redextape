import { beforeEach, describe, expect, it, type Mock, vi } from 'vitest'
import { LAMBDA_KEY, type LegKey, legOfKey } from '../../src/flag-keys'
import { History } from '../../src/history'
import type { LayoutNode } from '../../src/layout'
import { DEFAULT_SETTINGS, SETTINGS_IN_FLAGS } from '../../src/program-store'
import type { RecordEnd, RunReply } from '../../src/protocol'
import { defaultLegKey, type LegState, rewindLeg } from '../../src/sessions'
import { decodeLink, encodeLink } from '../../src/share-link'
import {
  LinkPositions,
  shortNotice as noticeOf,
  type PositionsDeps,
  type Short,
  stepsByRun,
  stepsByView,
  viewedShorts,
} from '../../src/share-positions'
import { defaultWorkspace, linkedWorkspace, serializeWorkspace, type Workspace } from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import { type LinkBeforeLlvmRun, linkBeforeLlvmRun } from '../links-before-llvm-run'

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

const RXM = defaultLegKey('rxm')
const TM = defaultLegKey('tm')
const CLIF = defaultLegKey('clif')
const ASM = defaultLegKey('asm')
const LLVM = defaultLegKey('llvm')
/** A second run of three kinds. */
const RXM_2 = 'rxm:7ff'
const TM_2 = 'tm:0:unary:auto'
const CLIF_2 = 'clif:0:speed'
const KEYS = [LAMBDA_KEY, RXM, RXM_2, TM, TM_2, CLIF, CLIF_2, ASM, LLVM]

/** The page's legs, one for each of `KEYS`, and the runs no view is to show. */
let legs: Map<LegKey, LegState<number>>
let unwanted: Set<LegKey>
let run: Mock<PositionsDeps['run']>
let short: Mock<PositionsDeps['short']>
let draw: Mock<PositionsDeps['draw']>
let awaiting: boolean
let positions: LinkPositions

beforeEach(() => {
  const fresh = (): LegState<number> => ({
    hist: new History<number>(RING - 1),
    budget: RING - 1,
    status: { available: true, reason: '' },
    done: null,
    playing: false,
    shown: false,
    epoch: 0,
    gen: 0,
    running: false,
    pressedAhead: new Map(),
    total: null,
    totalCapped: false,
  })
  legs = new Map(KEYS.map((key) => [key, fresh()]))
  unwanted = new Set()
  awaiting = false
  run = vi.fn((key: LegKey) => {
    leg(key).running = true
    leg(key).hist.follow(true)
  })
  short = vi.fn()
  draw = vi.fn()
  positions = new LinkPositions({
    wanted: (key) => !unwanted.has(key),
    legs: () => legs,
    run,
    awaitingRun: () => awaiting,
    short,
    draw,
  })
})

const leg = (key: LegKey): LegState<number> => legs.get(key) as LegState<number>
/** Steps by run, as `LinkPositions` takes them and gives them. */
const at = (steps: Readonly<Record<LegKey, number>>): Map<LegKey, number> => new Map(Object.entries(steps))

/** The link's compile, with `declined` legs unavailable. */
const compiled = (declined: readonly LegKey[] = [], gen = GEN): RunReply =>
  ({
    kind: 'compiled',
    gen,
    statuses: Object.fromEntries(KEYS.map((key) => [key, { available: !declined.includes(key), reason: '' }])),
    capped: {},
  }) as unknown as RunReply

/**
 * Frames for steps `from` to `to` on `key`'s leg, taken in as `replies.ts` takes them, an end ending the leg's run,
 * then heard; `done` as the reply says.
 */
function record(key: LegKey, from: number, to: number, done: RecordEnd | null, gen = GEN): void {
  const state = leg(key)
  for (let step = from; step <= to; step++) state.hist.push(step, 1)
  state.done = done
  if (state.running && done !== null) {
    state.running = false
    state.hist.follow(false)
  }
  const reply = { kind: 'frames', key, leg: legOfKey(key), gen, frames: [], done }
  positions.onReply(reply as unknown as RunReply)
}

const result = (gen = GEN): void => positions.onReply({ kind: 'result', gen } as unknown as RunReply)

/**
 * A link's CLIF position of step 1000, the leg run to it at the CLIF pass's `result`, after the stepper's first frames:
 * the start of each case that hides, holds or throws under that run.
 */
function runClifToLink(): void {
  positions.hold(GEN, at({ [CLIF]: 1000 }))
  positions.onReply(compiled())
  record(LAMBDA_KEY, 0, 4, null)
  result()
  record(CLIF, 0, 4, null)
  result()
  expect(run.mock.calls, 'precondition: the CLIF leg runs').toEqual([[CLIF, 1000]])
}

/** A step gesture on `key`'s leg, as `transport.ts` takes one: the leg taken from its link, and its run ended. */
function gesture(key: LegKey): void {
  delete leg(key).pending
  leg(key).running = false
  leg(key).hist.follow(false)
}

describe('LinkPositions', () => {
  it("gives each available leg its position once the link's compile says which exist, a declined leg's dropped", () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 3, [TM]: 2 }))
    expect(leg(LAMBDA_KEY).pending).toBeUndefined()
    positions.onReply(compiled([TM]))
    expect(leg(LAMBDA_KEY).pending).toBe(3)
    expect(leg(TM).pending).toBeUndefined()
    expect(leg(RXM).pending).toBeUndefined()
    expect(short).not.toHaveBeenCalled()
  })

  it("holds no position of step 0, which the link's `compiled` reply has put in the leg's ring", () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 0, [TM]: 2 }))
    positions.onReply(compiled())
    expect(leg(LAMBDA_KEY).pending).toBeUndefined()
    expect(leg(TM).pending).toBe(2)
  })

  it('seeks to the position once the frames hold it, mid-recording, and later frames leave it there', () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 3 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 1, null)
    expect(leg(LAMBDA_KEY).hist.currentStep).toBe(0)
    expect(leg(LAMBDA_KEY).pending).toBe(3)
    // THE POSITION IS THE NEWEST FRAME OF A RECORDING STILL GOING.
    record(LAMBDA_KEY, 2, 3, null)
    expect(leg(LAMBDA_KEY).hist.currentStep).toBe(3)
    expect(leg(LAMBDA_KEY).pending).toBeUndefined()
    expect(draw).toHaveBeenCalledTimes(1)
    record(LAMBDA_KEY, 4, 4, null)
    expect(leg(LAMBDA_KEY).hist.currentStep).toBe(3)
    record(LAMBDA_KEY, 5, 6, 'ended')
    expect(leg(LAMBDA_KEY).hist.currentStep).toBe(3)
    expect(short).not.toHaveBeenCalled()
  })

  it('seeks to a position that is the newest frame of a first fill, and runs nothing for it', () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 4 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 4, null)
    expect(leg(LAMBDA_KEY).hist.currentStep).toBe(4)
    expect(leg(LAMBDA_KEY).pending).toBeUndefined()
    result()
    expect(run).not.toHaveBeenCalled()
  })

  it('lands a position the ring has already dropped on its oldest kept step', () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 1 }))
    positions.onReply(compiled())
    // FOLLOWING, so that the frames drop the position's step: a ring keeps the frame under a head that stands still.
    leg(LAMBDA_KEY).hist.follow(true)
    record(LAMBDA_KEY, 0, 7, 'ended')
    expect(leg(LAMBDA_KEY).hist.oldestStep).toBe(3)
    expect(leg(LAMBDA_KEY).hist.currentStep).toBe(3)
  })

  it('clamps a position past a run that ended to its last step, and says so', () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 9 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 2, 'ended')
    expect(leg(LAMBDA_KEY).hist.currentStep).toBe(2)
    expect(leg(LAMBDA_KEY).pending).toBeUndefined()
    expect(short).toHaveBeenCalledWith([{ key: LAMBDA_KEY, wanted: 9, shown: 2, why: 'ended' }])
    result()
    expect(run).not.toHaveBeenCalled()
  })

  /** **THE NOTICE SAYS WHAT THE STEP LINE SAYS**: a λ run the memory limit stopped grew past it, and did not end. */
  it('clamps a λ position past where the memory limit stopped the run, and says the step is past the memory limit', () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 9 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 2, 'memory-limit')
    expect(leg(LAMBDA_KEY).hist.currentStep).toBe(2)
    expect(short).toHaveBeenCalledWith([{ key: LAMBDA_KEY, wanted: 9, shown: 2, why: 'memory-limit' }])
    expect(noticeOf(short.mock.lastCall?.[0] ?? [], [])).toBe(
      "the link's λ step 9 is past the memory limit — showing step 2",
    )
  })

  /**
   * **THE NOTICE SAYS WHAT THE STEP LINE SAYS, AT EVERY STOP A STEP CAP CANNOT LIFT**: a λ run its depth limit stopped,
   * an rxm or clif run a full stack, heap or saved-frames cap stopped, and an asm run a full stack or heap cap stopped,
   * each name the stop rather than the end.
   */
  it.each<[LegKey, RecordEnd, string]>([
    [LAMBDA_KEY, 'depth-refused', "λ step 9 is past the reducer's depth limit"],
    [RXM, 'stack-full', "rxm step 9 is past the call stack's cap"],
    [RXM, 'heap-full', "rxm step 9 is past the heap's cap"],
    [RXM, 'memory-full', "rxm step 9 is past the saved call frames' cap"],
    [CLIF, 'stack-full', "clif step 9 is past the call stack's cap"],
    [ASM, 'stack-full', "asm step 9 is past the call stack's cap"],
  ])('clamps a %s position where its run stopped at %s, and names that stop', (key, done, said) => {
    positions.hold(GEN, at({ [key]: 9 }))
    positions.onReply(compiled())
    record(key, 0, 2, done)
    expect(leg(key).hist.currentStep).toBe(2)
    expect(short).toHaveBeenCalledWith([{ key, wanted: 9, shown: 2, why: done }])
    expect(noticeOf(short.mock.lastCall?.[0] ?? [], [])).toBe(`the link's ${said} — showing step 2`)
  })

  it("is reached by a run to it, not before the run's result", () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 7 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 4, null)
    expect(run).not.toHaveBeenCalled()
    result()
    expect(run.mock.calls).toEqual([[LAMBDA_KEY, 7]])
    record(LAMBDA_KEY, 5, 6, null)
    expect(leg(LAMBDA_KEY).hist.currentStep, 'the run followed').toBe(6)
    record(LAMBDA_KEY, 7, 7, null)
    expect(leg(LAMBDA_KEY).hist.currentStep).toBe(7)
    expect(leg(LAMBDA_KEY).pending).toBeUndefined()
    expect(leg(LAMBDA_KEY).running, 'the run over at its step').toBe(false)
    record(LAMBDA_KEY, 8, 9, null)
    expect(leg(LAMBDA_KEY).hist.currentStep, 'followed no further').toBe(7)
    result()
    expect(run).toHaveBeenCalledTimes(1)
    expect(short).not.toHaveBeenCalled()
  })

  /**
   * **THE NEXT LEG RUNS WHEN THE ONE BEFORE IT REACHES ITS STEP**, which posts no `result`, as well as at a `result`.
   * The CLIF pass records after the run's `result` and posts one of its own, which comes here while λ runs.
   */
  it('runs one leg at a time, λ, rxm, TM, clif, asm', () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 7, [RXM]: 7, [TM]: 7, [CLIF]: 7, [ASM]: 7 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 4, null)
    record(RXM, 0, 4, null)
    record(TM, 0, 4, null)
    result()
    expect(run.mock.calls).toEqual([[LAMBDA_KEY, 7]])
    record(CLIF, 0, 4, null)
    record(ASM, 0, 4, null)
    result()
    expect(run.mock.calls, "at the CLIF pass's result, while λ runs").toEqual([[LAMBDA_KEY, 7]])
    record(LAMBDA_KEY, 5, 7, null)
    expect(run.mock.calls).toEqual([
      [LAMBDA_KEY, 7],
      [RXM, 7],
    ])
    record(RXM, 5, 7, null)
    expect(run.mock.calls).toEqual([
      [LAMBDA_KEY, 7],
      [RXM, 7],
      [TM, 7],
    ])
    record(TM, 5, 7, null)
    expect(run.mock.calls).toEqual([
      [LAMBDA_KEY, 7],
      [RXM, 7],
      [TM, 7],
      [CLIF, 7],
    ])
    record(CLIF, 5, 7, null)
    expect(run.mock.calls).toEqual([
      [LAMBDA_KEY, 7],
      [RXM, 7],
      [TM, 7],
      [CLIF, 7],
      [ASM, 7],
    ])
    record(ASM, 5, 7, null)
    expect(leg(ASM).hist.currentStep).toBe(7)
    expect(leg(ASM).running).toBe(false)
  })

  it('gives each run its own step', () => {
    positions.hold(GEN, at({ [RXM]: 3, [RXM_2]: 2 }))
    expect(positions.pendingFor(GEN)).toEqual(at({ [RXM]: 3, [RXM_2]: 2 }))
    positions.onReply(compiled())
    expect([leg(RXM).pending, leg(RXM_2).pending]).toEqual([3, 2])
    record(RXM_2, 0, 4, null)
    expect(leg(RXM_2).hist.currentStep).toBe(2)
    expect(positions.pendingFor(GEN)).toEqual(at({ [RXM]: 3 }))
    record(RXM, 0, 4, null)
    expect(leg(RXM).hist.currentStep).toBe(3)
    expect(positions.pendingFor(GEN)).toEqual(at({}))
  })

  it('runs two runs of a leg one at a time, in the order held, after those of the legs before it', () => {
    const order = [TM_2, TM, CLIF_2, CLIF]
    positions.hold(GEN, at({ [CLIF_2]: 7, [CLIF]: 7, [TM_2]: 7, [TM]: 7 }))
    positions.onReply(compiled())
    for (const key of [TM, TM_2, CLIF]) record(key, 0, 4, null)
    result()
    order.forEach((key, i) => {
      expect(run.mock.calls, key).toEqual(order.slice(0, i + 1).map((ran) => [ran, 7]))
      // One clif run's `result` comes with no frame of the other's.
      if (key === TM_2) record(CLIF_2, 0, 4, null)
      if (key === TM_2) result()
      record(key, 5, 7, null)
    })
    expect(run).toHaveBeenCalledTimes(4)
  })

  /** Its views go on showing it until the run chosen in its place is ready, and their step line is not to move. */
  it('leaves a run that no view is to show where it is, and passes on no step of it', () => {
    positions.hold(GEN, at({ [RXM]: 3, [RXM_2]: 7, [TM]: 7 }))
    unwanted.add(RXM)
    positions.onReply(compiled())
    expect(leg(RXM).pending, 'before the compile answers').toBeUndefined()
    unwanted.add(RXM_2)
    expect(positions.pendingFor(GEN)).toEqual(at({ [TM]: 7 }))
    record(RXM_2, 0, 4, null)
    record(TM, 0, 4, null)
    result()
    expect(run.mock.calls).toEqual([[TM, 7]])
    record(RXM_2, 5, 6, 'ended')
    expect([leg(RXM_2).hist.currentStep, leg(RXM_2).pending]).toEqual([0, 7])
    expect(short).not.toHaveBeenCalled()
  })

  it('drops an asm position when asm-listing is not executable (arm64 or declined)', () => {
    positions.hold(GEN, at({ [ASM]: 12 }))
    positions.onReply(compiled())
    expect(leg(ASM).pending).toBe(12)
    positions.onReply({
      kind: 'asm-listing',
      key: ASM,
      gen: GEN,
      epoch: 1,
      listing: null,
      executable: false,
    } as unknown as RunReply)
    expect(leg(ASM).pending, 'another epoch').toBe(12)
    positions.onReply({
      kind: 'asm-listing',
      key: ASM,
      gen: GEN,
      epoch: 0,
      listing: null,
      executable: false,
    } as unknown as RunReply)
    expect(leg(ASM).pending).toBeUndefined()
    result()
    expect(run).not.toHaveBeenCalled()
  })

  /**
   * **A CLIF OR LLVM STEPPER IS BUILT AFTER THE RUN'S `result`**, and the frames in the leg's ring are what say it exists:
   * the run's `result` comes with the ring empty, and the leg's frames alone run nothing before a `result` follows.
   */
  it.each([
    ['CLIF', CLIF],
    ['llvm', LLVM],
  ])('runs a %s position on the first result once the stepper exists', (_, key) => {
    positions.hold(GEN, at({ [key]: 7 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 4, null)
    result()
    expect(run, "at the run's result, the leg's ring empty").not.toHaveBeenCalled()
    record(key, 0, 4, null)
    expect(run, "on the leg's frames, before its pass's result").not.toHaveBeenCalled()
    result()
    expect(run.mock.calls).toEqual([[key, 7]])
  })

  /**
   * **A CLIF LEG THAT STARTS OVER WITH ITS POSITION PENDING HAS NO STEPPER TO RUN**, whatever `result` came for the one
   * before: it runs at a `result` after its new frames. **THIS PINS `LinkPositions`' CLIF EPOCH CHECK ALONE**, on a leg
   * emptied here by hand; that a view hidden and shown again brings one with the step pending is `view-legs.test.ts`'s.
   */
  it('runs a CLIF position again, on a leg started over, only at a result after its new frames', () => {
    runClifToLink()
    rewindLeg(leg(CLIF))
    result()
    expect(run.mock.calls, 'while the ring is empty').toEqual([[CLIF, 1000]])
    leg(CLIF).epoch += 1
    leg(CLIF).hold = { rewinding: false }
    positions.onReply({
      kind: 'clif-listing',
      key: CLIF,
      gen: GEN,
      epoch: leg(CLIF).epoch,
      listing: { functions: [], rows: [] },
      error: null,
    } as unknown as RunReply)
    expect(run.mock.calls, 'while held').toEqual([[CLIF, 1000]])
    delete leg(CLIF).hold
    record(CLIF, 0, 4, null)
    expect(run.mock.calls, "before the new stepper's result").toEqual([[CLIF, 1000]])
    result()
    expect(run.mock.calls).toEqual([
      [CLIF, 1000],
      [CLIF, 1000],
    ])
  })

  /**
   * **A HELD CLIF RING KEEPS THE FRAMES IT HAD** under the epoch of the recording it waits for (`LegHold`), so a
   * `result` during the hold says nothing of a stepper for that epoch: the leg runs at a `result` after the new frames.
   * **THIS PINS `LinkPositions`' CLIF EPOCH CHECK ALONE**, the epoch a `result` marks only while the ring has frames and
   * the leg is not held.
   */
  it('runs a CLIF position after a hold only at a result after the new frames', () => {
    runClifToLink()
    leg(CLIF).running = false
    leg(CLIF).hist.follow(false)
    leg(CLIF).epoch += 1
    leg(CLIF).hold = { rewinding: false }
    result()
    expect(run.mock.calls, 'while held').toEqual([[CLIF, 1000]])
    // AS `replies.ts`'S `takeHeld` TAKES THE HOLD'S FIRST FRAMES.
    delete leg(CLIF).hold
    leg(CLIF).hist.clear()
    record(CLIF, 0, 4, null)
    expect(run.mock.calls, "before the new stepper's result").toEqual([[CLIF, 1000]])
    result()
    expect(run.mock.calls).toEqual([
      [CLIF, 1000],
      [CLIF, 1000],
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
      key: CLIF,
      gen: GEN,
      epoch,
      listing: null,
      error: 'threw',
    })
    positions.onReply(threw(1))
    expect(leg(CLIF).pending, 'a reason of another epoch').toBe(1000)
    // AS `replies.ts` TAKES IT IN: no `done` comes for the run.
    leg(CLIF).running = false
    leg(CLIF).hist.follow(false)
    positions.onReply(threw(0))
    expect(leg(CLIF).pending).toBeUndefined()
    result()
    expect(run).toHaveBeenCalledTimes(1)
    expect(leg(CLIF).running).toBe(false)
    expect(short).not.toHaveBeenCalled()
  })

  it.each([
    [CLIF, CLIF_2, 'clif-listing'],
    [ASM, 'asm:0:speed:x86-64', 'asm-listing'],
    [LLVM, 'llvm:7ff', 'llvm-listing'],
  ])('hears only of its own run, not of another the page holds: %s', (key, other, kind) => {
    positions.hold(GEN, at({ [key]: 1000 }))
    positions.onReply(compiled([key]))
    expect(leg(key).pending, 'the other one can run, and this one cannot').toBeUndefined()

    positions.hold(GEN, at({ [key]: 1000 }))
    positions.onReply(compiled())
    const none = { kind, gen: GEN, epoch: 0, listing: null, executable: false, error: 'threw' }
    positions.onReply({ ...none, key: other } as unknown as RunReply)
    expect(leg(key).pending, 'the other one has no listing').toBe(1000)
    positions.onReply({ ...none, key } as unknown as RunReply)
    expect(leg(key).pending).toBeUndefined()
  })

  it('stops a position past the step cap at the cap, says so, and runs the next leg', () => {
    positions.hold(GEN, at({ [RXM]: 1000, [TM]: 9 }))
    positions.onReply(compiled())
    record(RXM, 0, 4, null)
    record(TM, 0, 4, null)
    result()
    expect(run.mock.calls, 'precondition: rxm runs').toEqual([[RXM, 1000]])
    record(RXM, 5, 8, 'capped')
    expect(leg(RXM).hist.currentStep).toBe(8)
    expect(leg(RXM).pending).toBeUndefined()
    expect(short).toHaveBeenCalledWith([{ key: RXM, wanted: 1000, shown: 8, why: 'capped' }])
    expect(run.mock.calls).toEqual([
      [RXM, 1000],
      [TM, 9],
    ])
  })

  /**
   * **A STOPPED RUN POSTS NO `done` AND NO `result`**: the leg follows its head again, and its frames are what hand the
   * link on.
   */
  it('hands the link on when a gesture takes the running leg', () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 1000, [TM]: 1000 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 4, null)
    record(TM, 0, 4, null)
    result()
    expect(run.mock.calls, 'precondition: λ runs').toEqual([[LAMBDA_KEY, 1000]])
    gesture(LAMBDA_KEY)
    record(LAMBDA_KEY, 5, 6, null)
    expect(run.mock.calls).toEqual([
      [LAMBDA_KEY, 1000],
      [TM, 1000],
    ])
  })

  /** **A REWIND POSTS NO `done` AND NO `result`**: the rewound fill's frames hand the link on. */
  it('hands the link on when ↺ rewinds the running leg', () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 1000, [TM]: 1000 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 4, null)
    record(TM, 0, 4, null)
    result()
    expect(run.mock.calls, 'precondition: λ runs').toEqual([[LAMBDA_KEY, 1000]])
    delete leg(LAMBDA_KEY).pending
    rewindLeg(leg(LAMBDA_KEY))
    record(LAMBDA_KEY, 0, 2, null)
    expect(run.mock.calls).toEqual([
      [LAMBDA_KEY, 1000],
      [TM, 1000],
    ])
  })

  it('runs nothing while the program session awaits a run', () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 7 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 4, null)
    awaiting = true
    result()
    expect(run).not.toHaveBeenCalled()
  })

  it('drops every position at a reply of another generation, whether held or pending', () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 3 }))
    positions.onReply(compiled([], GEN + 1))
    expect(leg(LAMBDA_KEY).pending).toBeUndefined()
    positions.hold(GEN, at({ [LAMBDA_KEY]: 3 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 1, null, GEN + 1)
    expect(leg(LAMBDA_KEY).pending).toBeUndefined()
    record(LAMBDA_KEY, 2, 4, null)
    // WHERE THE RUN OPENED, NOT THE DROPPED POSITION'S STEP 3.
    expect(leg(LAMBDA_KEY).hist.currentStep).toBe(0)
  })

  it('drops every position when the compile answers with no run, or the worker fails', () => {
    for (const kind of ['no-session', 'worker-error'] as const) {
      positions.hold(GEN, at({ [RXM]: 3 }))
      positions.onReply(compiled())
      expect(leg(RXM).pending).toBe(3)
      positions.onReply({ kind, gen: GEN } as unknown as RunReply)
      expect(leg(RXM).pending, kind).toBeUndefined()
    }
  })

  it("drops an earlier link's pending positions when a new link's are held", () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 3, [RXM]: 3 }))
    positions.onReply(compiled())
    positions.hold(GEN + 1, at({ [TM]: 2 }))
    expect([leg(LAMBDA_KEY).pending, leg(RXM).pending]).toEqual([undefined, undefined])
    positions.onReply(compiled([], GEN + 1))
    expect(leg(TM).pending).toBe(2)
  })

  it("forgets one leg's held position, which the link's compile then gives no leg, and keeps the others", () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 3, [CLIF]: 2 }))
    positions.forget(CLIF)
    expect(positions.pendingFor(GEN)).toEqual(at({ [LAMBDA_KEY]: 3 }))
    positions.onReply(compiled())
    expect(leg(CLIF).pending).toBeUndefined()
    expect(leg(LAMBDA_KEY).pending).toBe(3)
  })

  it('forgets the step of one run of a leg and keeps the other’s, held or pending', () => {
    for (const heard of [false, true]) {
      positions.hold(GEN, at({ [RXM]: 3, [RXM_2]: 2 }))
      if (heard) positions.onReply(compiled())
      positions.forget(RXM)
      expect(positions.pendingFor(GEN), String(heard)).toEqual(at({ [RXM_2]: 2 }))
    }
  })

  it("forgets one leg's pending position and keeps the others", () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 3, [CLIF]: 2 }))
    positions.onReply(compiled())
    expect(leg(CLIF).pending, 'precondition: the position is pending on its leg').toBe(2)
    positions.forget(CLIF)
    expect(leg(CLIF).pending).toBeUndefined()
    expect(leg(LAMBDA_KEY).pending).toBe(3)
    expect(positions.pendingFor(GEN)).toEqual(at({ [LAMBDA_KEY]: 3 }))
  })

  /**
   * **AN OPEN'S CLAMPS SHARE ONE NOTICE** (spec §5.4's note of 2026-10-01): each leg stopped short is said with every
   * one before it in the same open, so a later clamp's notice does not take an earlier one's off the line unsaid.
   */
  it('names every leg stopped short so far, the earlier with the later', () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 9, [RXM]: 9 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 2, 'ended')
    expect(short).toHaveBeenLastCalledWith([{ key: LAMBDA_KEY, wanted: 9, shown: 2, why: 'ended' }])
    record(RXM, 0, 3, 'ended')
    expect(short).toHaveBeenCalledTimes(2)
    expect(short).toHaveBeenLastCalledWith([
      { key: LAMBDA_KEY, wanted: 9, shown: 2, why: 'ended' },
      { key: RXM, wanted: 9, shown: 3, why: 'ended' },
    ])
  })

  it('names a leg past the step cap with one whose run ended', () => {
    positions.hold(GEN, at({ [RXM]: 9, [TM]: 1000 }))
    positions.onReply(compiled())
    record(RXM, 0, 3, 'ended')
    record(TM, 0, 4, null)
    result()
    record(TM, 5, 8, 'capped')
    expect(short).toHaveBeenCalledTimes(2)
    expect(short).toHaveBeenLastCalledWith([
      { key: RXM, wanted: 9, shown: 3, why: 'ended' },
      { key: TM, wanted: 1000, shown: 8, why: 'capped' },
    ])
  })

  it('names only the legs of the latest open', () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 9 }))
    positions.onReply(compiled())
    record(LAMBDA_KEY, 0, 2, 'ended')
    positions.hold(GEN + 1, at({ [RXM]: 9 }))
    positions.onReply(compiled([], GEN + 1))
    record(RXM, 0, 3, 'ended', GEN + 1)
    expect(short).toHaveBeenLastCalledWith([{ key: RXM, wanted: 9, shown: 3, why: 'ended' }])
  })

  /**
   * **WHAT A SHARE CARRIES FOR A LEG STILL GOING TO ITS LINK'S STEP** (spec §5.1's note of 2026-10-01): that step,
   * held while the link's compile runs and pending on its leg after, for the compile that generation names; none for
   * any other, whose program is not the link's.
   */
  it("answers the positions not yet reached for the link's compile, held or pending", () => {
    positions.hold(GEN, at({ [LAMBDA_KEY]: 3, [TM]: 2 }))
    expect(positions.pendingFor(GEN)).toEqual(at({ [LAMBDA_KEY]: 3, [TM]: 2 }))
    positions.onReply(compiled([TM]))
    expect(positions.pendingFor(GEN)).toEqual(at({ [LAMBDA_KEY]: 3 }))
    record(LAMBDA_KEY, 0, 4, null)
    expect(leg(LAMBDA_KEY).pending).toBeUndefined()
    expect(positions.pendingFor(GEN)).toEqual(at({}))
  })

  it('answers none for another compile, or with no link held', () => {
    expect(positions.pendingFor(GEN)).toEqual(at({}))
    positions.hold(GEN, at({ [LAMBDA_KEY]: 3 }))
    expect(positions.pendingFor(GEN + 1)).toEqual(at({}))
    positions.onReply(compiled())
    expect(leg(LAMBDA_KEY).pending).toBe(3)
    expect(positions.pendingFor(GEN + 1)).toEqual(at({}))
  })

  it('hears nothing with no link held, and nothing from a λ tree', () => {
    record(LAMBDA_KEY, 0, 4, null)
    result()
    expect(run).not.toHaveBeenCalled()
    positions.hold(GEN, at({ [LAMBDA_KEY]: 3 }))
    positions.onReply({ kind: 'lambda-tree', gen: GEN + 1 } as unknown as RunReply)
    positions.onReply(compiled())
    expect(leg(LAMBDA_KEY).pending).toBe(3)
  })
})

/** The steps of a link, by the views of its workspace, against the runs they are steps of. */
describe('the runs a link has steps of', () => {
  const leaf = (id: string, pane: 'rxm' | 'llvm' | 'tm' | 'asm'): LayoutNode => ({ kind: 'leaf', id, pane })
  const showing = (children: LayoutNode[], flags: Workspace['flags']): Workspace => ({
    ...defaultWorkspace('wide'),
    tree: { kind: 'split', dir: 'row', sizes: children.map(() => 1 / children.length), children },
    flags,
  })
  /** Two rxm views at different flags and an llvm view, which has a run of its own, and no TM view. */
  const VIEWS = showing([leaf('rxm-0', 'rxm'), leaf('llvm-0', 'llvm'), leaf('rxm-1', 'rxm')], {
    'rxm-0': { kind: 'rxm', line: '-O2' },
    'llvm-0': { kind: 'llvm', line: '-O1' },
    'rxm-1': { kind: 'rxm', line: '-O1' },
  })
  const keyOf: Parameters<typeof stepsByView>[1] = (kind, line) => `${kind}:${line}`
  const opened = (workspace: Workspace, more: object) =>
    ({ kind: 'whole', ...DEFAULT_SETTINGS, workspace, ...more }) as unknown as Parameters<typeof stepsByRun>[0]
  const DEFAULT_TM = 'tm:--encoding symbolic'
  const STANDING = at({ lambda: 7, 'rxm:-O2': 4, 'rxm:-O1': 9, [DEFAULT_TM]: 2, 'llvm:-O1': 11 })

  it('are the first of each leg’s by leg, and the others’ by view', () => {
    const made = stepsByView(VIEWS, keyOf, (key) => STANDING.get(key))
    expect(made).toEqual({ positions: { lambda: 7, rxm: 4, tm: 2, llvm: 11 }, steps: { 'rxm-1': 9 } })
    expect([...stepsByRun(opened(VIEWS, made), keyOf)], 'in LEGS’ order').toEqual([...STANDING])
  })

  it('have no steps by view where each leg has one run, nor any for a run that stands nowhere', () => {
    const one = showing([leaf('rxm-0', 'rxm'), leaf('rxm-1', 'rxm')], {})
    expect(stepsByView(one, keyOf, (key) => (key === 'rxm:' ? 3 : undefined))).toEqual({ positions: { rxm: 3 } })
    expect(stepsByView(showing([leaf('rxm-0', 'rxm')], {}), keyOf, () => undefined)).toEqual({ positions: {} })
  })

  /** Without one, a link's llvm view is one from before its run had a step (`share-link.ts`'s `llvmOnRxm`). */
  it('have one for each llvm run shown, 0 where it has no step yet', () => {
    expect(stepsByView(VIEWS, keyOf, () => undefined)).toEqual({ positions: { llvm: 0 } })
    const two = showing([leaf('llvm-0', 'llvm'), leaf('llvm-1', 'llvm'), leaf('llvm-2', 'llvm')], {
      'llvm-1': { kind: 'llvm', line: '-O1' },
    })
    expect(stepsByView(two, keyOf, () => undefined)).toEqual({ positions: { llvm: 0 }, steps: { 'llvm-1': 0 } })
    expect(stepsByView(two, keyOf, (key) => (key === 'llvm:-O1' ? 8 : undefined))).toEqual({
      positions: { llvm: 0 },
      steps: { 'llvm-1': 8 },
    })
  })

  /** A page from before llvm views had runs of their own knows no llvm step, and opens a link with one as a program. */
  it('have none for an llvm run that no view in the link shows, as where its last view is hidden', () => {
    const shown = showing([leaf('rxm-0', 'rxm'), leaf('llvm-0', 'llvm')], {})
    const hidden = linkedWorkspace({ ...shown, tree: leaf('rxm-0', 'rxm'), arrangements: { llvm: shown.tree } })
    const standing = at({ 'rxm:': 3, 'clif:': 5, 'llvm:': 7, 'asm:': 6 })
    const stepOf = (key: LegKey) => standing.get(key)
    expect(stepsByView(hidden, keyOf, stepOf), 'a clif or asm run’s stays').toEqual({
      positions: { rxm: 3, clif: 5, asm: 6 },
    })
    expect(stepsByView(shown, keyOf, stepOf).positions, 'and it has one while shown').toHaveProperty('llvm', 7)
  })

  /** An arm64 listing has no step, and the view beside it is to open where it stands. */
  it.each([
    ['first', ['asm-0', 'asm-1']],
    ['second', ['asm-1', 'asm-0']],
  ] as const)('have the step of an x86-64 view beside an arm64 one, that being the %s', (_, [first, second]) => {
    const views = showing([leaf(first, 'asm'), leaf(second, 'asm')], {
      'asm-0': { kind: 'asm', line: '--target arm64' },
    })
    const made = stepsByView(views, keyOf, (key) => (key === 'asm:' ? 5 : undefined))
    expect([...stepsByRun(opened(views, made), keyOf)]).toEqual([['asm:', 5]])
  })

  it('take a view parked by another arrangement after those on screen', () => {
    const tm = showing([leaf('tm-0', 'tm')], { 'tm-0': { kind: 'tm', line: '--encoding unary' } })
    const standing = (key: LegKey) => at({ 'tm:--encoding unary': 5, [DEFAULT_TM]: 6 }).get(key)
    const parked = { ...tm, tree: leaf('rxm-0', 'rxm'), arrangements: { tm: tm.tree } }
    expect(stepsByView(parked, keyOf, standing).positions, 'the one TM view').toEqual({ tm: 5 })
    const second = { ...parked, tree: leaf('tm-1', 'tm') }
    expect(stepsByView(second, keyOf, standing)).toEqual({ positions: { tm: 6 }, steps: { 'tm-0': 5 } })
  })

  it.each(['toString', 'constructor', '__proto__'])('are none for a view named %s that the link has none for', (id) => {
    const line = { kind: 'rxm', line: '-O1' } as const
    const two = showing([leaf('rxm-0', 'rxm'), leaf(id, 'rxm')], Object.fromEntries([[id, line]]))
    expect(stepsByRun(opened(two, { positions: { rxm: 4 }, steps: { 'rxm-0': 9 } }), keyOf)).toEqual(at({ 'rxm:': 4 }))
    const steps = Object.fromEntries([[id, 9]])
    expect(stepsByRun(opened(two, { positions: { rxm: 4 }, steps }), keyOf), 'and its own where it has one').toEqual(
      at({ 'rxm:': 4, 'rxm:-O1': 9 }),
    )
  })

  /** The steps `fragment` has, on a page that takes every line but `refused` of a kind. */
  const stepsOf = async (fragment: string, refused?: string) => {
    const read = await decodeLink(fragment, ['binary'], [], (kind, line) => `${kind}:${line}` !== refused)
    if (read.kind !== 'whole') throw new Error(`the link opened as ${read.kind}`)
    return stepsByRun(read, keyOf)
  }

  /** In each such link the rxm run stands at 30 at `-O0` and at 20 at `-O2`. */
  it.each<[LinkBeforeLlvmRun, Record<LegKey, number>]>([
    ['llvm at -O2', { 'rxm:-O2': 20 }],
    ['llvm at -O2, rxm', { 'rxm:-O2': 20, 'rxm:': 30 }],
    ['rxm, llvm at -O2', { 'rxm:': 30 }],
    ['llvm at -O2, rxm, rxm at -O2', { 'rxm:-O2': 20, 'rxm:': 30 }],
  ])('are the rxm runs’ alone in a link whose llvm view showed one: %s', async (views, rxm) => {
    const more = { lambda: 5, 'tm:--encoding symbolic': 9 }
    expect(await stepsOf(await linkBeforeLlvmRun(views))).toEqual(at({ ...more, ...rxm }))
  })

  /** Its views have no lines, so each is at the link's settings, and `rxm` has the one rxm run's step. */
  it('are the rxm run’s alone in a link from before views had flags, with an llvm view before the rxm one', async () => {
    const fragment = await linkBeforeFlags({
      program: '1',
      language: 'redextape',
      encoding: 'binary',
      workspace: serializeWorkspace(showing([leaf('llvm-0', 'llvm'), leaf('rxm-0', 'rxm')], null)),
      positions: { rxm: 30 },
    })
    expect(await decodeLink(fragment, ['binary'], [], () => true)).toHaveProperty('llvmOnRxm', true)
    expect(await stepsOf(fragment)).toEqual(at({ 'rxm:': 30 }))
  })

  it('leave out, in such a link, that of a run whose line this build refuses, and no other', async () => {
    const link = await linkBeforeLlvmRun('llvm at -O2, rxm, rxm at -O2')
    const rest = { lambda: 5, 'tm:--encoding symbolic': 9 }
    expect(await stepsOf(link, 'llvm:-O2')).toEqual(at({ ...rest, 'rxm:': 30 }))
    expect(await stepsOf(link, 'rxm:-O2')).toEqual(at({ ...rest, 'rxm:-O2': 20, 'rxm:': 30 }))
  })

  it('are the llvm runs’ own in a link made now, one shared before they have a step too', async () => {
    const views = showing([leaf('llvm-0', 'llvm'), leaf('rxm-0', 'rxm'), leaf('llvm-1', 'llvm')], {
      'llvm-0': { kind: 'llvm', line: '-O2' },
    })
    const made = (steps: Record<LegKey, number>) =>
      encodeLink({
        ...SETTINGS_IN_FLAGS,
        program: '1',
        language: 'redextape',
        workspace: serializeWorkspace(views),
        ...stepsByView(views, keyOf, (key) => at(steps).get(key)),
      })
    const all = { 'rxm:': 30, 'llvm:-O2': 7, 'llvm:': 8 }
    expect(await stepsOf(await made(all))).toEqual(at(all))
    expect(await stepsOf(await made({ 'rxm:': 30 }))).toEqual(at({ 'rxm:': 30, 'llvm:-O2': 0, 'llvm:': 0 }))
    expect(await stepsOf(await made(all), 'llvm:-O2'), 'the first one’s line refused').toEqual(
      at({ 'rxm:': 30, 'llvm:': 8 }),
    )
  })

  it('are those of its settings in a link from before views had flags, with a view of the leg or none', () => {
    const more = { encoding: 'unary', positions: { rxm: 3, tm: 5 } }
    const steps = at({ 'rxm:': 3, 'tm:--encoding unary': 5 })
    expect(stepsByRun(opened({ ...VIEWS, flags: null }, more), keyOf)).toEqual(steps)
    expect(stepsByRun(opened(showing([leaf('tm-0', 'tm')], null), more), keyOf)).toEqual(steps)
  })
})

/** **WHICH LEGS STOPPED SHORT THE NOTICE NAMES**: those whose run a view on the page shows, and no other. */
describe('viewedShorts', () => {
  const rxm: Short = { key: RXM, wanted: 500, shown: 84, why: 'ended' }
  const tm: Short = { key: TM, wanted: 9000, shown: 2870, why: 'ended' }

  it('names each run a view shows, once for two views of it, and leaves out one no view shows', () => {
    expect(viewedShorts([rxm, tm], [RXM])).toEqual([rxm])
    expect(viewedShorts([rxm, tm], [RXM, TM])).toEqual([rxm, tm])
    expect(viewedShorts([rxm, tm], [CLIF, LLVM, RXM_2])).toEqual([])
    expect(viewedShorts([rxm], [RXM, RXM])).toEqual([rxm])
  })
})

/**
 * **WHAT THE OPEN'S NOTICE SAYS ABOUT THE LEGS STOPPED SHORT** (spec §5.4's note of 2026-10-01): one leg in the words
 * it had before the note; several with the same reason in one clause; mixed reasons in a clause each, the first leg's
 * first. Legs go in `LEGS`' order, whatever order they stopped in.
 */
describe('shortNotice', () => {
  const ended = (key: LegKey, wanted: number, shown: number): Short => ({ key, wanted, shown, why: 'ended' })
  const capped = (key: LegKey, wanted: number, shown: number): Short => ({ key, wanted, shown, why: 'capped' })
  /** The notice of `shorts` where the views show one run of each leg. */
  const shortNotice = (shorts: readonly Short[]): string =>
    noticeOf(
      shorts,
      [LAMBDA_KEY, RXM, TM].map((key) => ({ key, flags: '' })),
    )

  it('says one leg past the end of its run, and the step it shows', () => {
    expect(shortNotice([ended(LAMBDA_KEY, 5000, 951)])).toBe(
      "the link's λ step 5,000 is past the end of this run — showing step 951",
    )
  })

  it('says one leg past the step cap, and the step it shows', () => {
    expect(shortNotice([capped(TM, 9000000, 5000000)])).toBe(
      "the link's TM step 9,000,000 is past the step cap — showing step 5,000,000",
    )
  })

  it('says two legs with the same reason in one clause, each with the step it shows', () => {
    expect(shortNotice([ended(RXM, 100, 5), ended(LAMBDA_KEY, 100, 7)])).toBe(
      "the link's λ step 100 and rxm step 100 are past the end of this run — showing λ step 7 and rxm step 5",
    )
  })

  it('says three legs with the same reason in one clause', () => {
    expect(shortNotice([ended(LAMBDA_KEY, 100, 7), ended(RXM, 100, 5), ended(TM, 9000, 2870)])).toBe(
      "the link's λ step 100, rxm step 100 and TM step 9,000 are past the end of this run — " +
        'showing λ step 7, rxm step 5 and TM step 2,870',
    )
  })

  it('says mixed reasons in a clause each', () => {
    expect(shortNotice([capped(TM, 9000000, 5000000), ended(RXM, 500, 84)])).toBe(
      "the link's rxm step 500 is past the end of this run — showing step 84; " +
        'its TM step 9,000,000 is past the step cap — showing step 5,000,000',
    )
  })

  it('says a depth refusal and a full cap each by its stop, in a clause each', () => {
    expect(
      shortNotice([
        { key: RXM, wanted: 2000000, shown: 99812, why: 'stack-full' },
        { key: LAMBDA_KEY, wanted: 500, shown: 84, why: 'depth-refused' },
      ]),
    ).toBe(
      "the link's λ step 500 is past the reducer's depth limit — showing step 84; " +
        "its rxm step 2,000,000 is past the call stack's cap — showing step 99,812",
    )
  })

  it('says mixed reasons for three legs, two of them sharing one', () => {
    expect(shortNotice([capped(TM, 9000000, 5000000), ended(LAMBDA_KEY, 500, 84), capped(RXM, 2000000, 1500000)])).toBe(
      "the link's λ step 500 is past the end of this run — showing step 84; its rxm step 2,000,000 and TM step " +
        '9,000,000 are past the step cap — showing rxm step 1,500,000 and TM step 5,000,000',
    )
  })

  it('tells two runs of one leg apart by their flags, as the results line does', () => {
    const shown = [
      { key: LAMBDA_KEY, flags: '' },
      { key: RXM_2, flags: '-O2' },
      { key: RXM, flags: '' },
      { key: RXM_2, flags: '--opt-level 2' },
    ]
    expect(noticeOf([ended(RXM, 100, 5), ended(RXM_2, 90, 4), ended(LAMBDA_KEY, 80, 3)], shown)).toBe(
      "the link's λ step 80, rxm (-O2) step 90 and rxm (-O0) step 100 are past the end of this run — " +
        'showing λ step 3, rxm (-O2) step 4 and rxm (-O0) step 5',
    )
  })
})
