import { beforeEach, describe, expect, it, onTestFinished } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import type { LegKey } from '../../src/flag-keys'
import { type LayoutNode, splitLeaf } from '../../src/layout'
import type { RunReply } from '../../src/protocol'
import { DEFAULT_LINE, type FlagKind, parseLine } from '../../src/view-flags'
import { SETTLE_MS } from '../../src/view-legs'
import { EXAMPLE } from './capped-steps'
import { capSessionWorkers, type Heard, LOOP_SHORT, repliesOf, requestsOf, sleep } from './clif-fixture'
import {
  chooseEncoding,
  chooseListing,
  chooseTarget,
  controlName,
  enterWidth,
  everyFrame,
  frames,
  heightOf,
  holdTimers,
  isShown,
  paneByLeaf,
  pressable,
  rect,
  results,
  retype,
  segments,
  sourceBeside,
  stateIdle,
  stepTextOf,
  until,
} from './harness'
import { hearMount, onArm64, open, pressLevel, steps, typeFlags } from './own-flags-fixture'

/**
 * **A CHANGE OF A VIEW'S FLAGS SHOWS WHAT WAS THERE AND THEN WHAT IS TO STAY, AND NO THIRD THING BETWEEN.** The
 * worker's replies come to the page one at a time, each on screen for frames of its own before the next, and what a
 * person sees is read in every frame. Each thing read has at most two values, an old one and a new one, and goes from
 * the first to the second once. **EACH THING BY ITSELF**: the results line has a run's count after the view has the
 * run.
 *
 * What has a third value is named where it is let: `Change.let`.
 */

/** How long each reply is on screen alone, at least: the TM's recording comes in many. */
const GAP_MS = 120
const TM_GAP_MS = 12

type Ear = ReturnType<typeof hearMount>
type Look = Readonly<Record<string, string>>

/** What `leaf`'s view shows, by what a person would call it. */
function lookOf(leaf: string): Look {
  const pane = paneByLeaf(leaf)
  const header = pane.querySelector('.view-header') as HTMLElement
  const listing = pane.querySelector('[aria-rowcount]')
  const shown = (selector: string) => [...pane.querySelectorAll<HTMLElement>(selector)].filter(isShown)
  const name = shown('.tm-state')[0]
  return {
    'the buttons that are off': shown('.controls button')
      .filter((b) => !pressable(b as HTMLButtonElement))
      .map(controlName)
      .join(', '),
    'the step line': stepTextOf(leaf),
    'the words for a listing to come': shown('.clif-notice, .asm-notice, .llvm-notice, .llvm-held-note')
      .map((el) => el.textContent)
      .join(' | '),
    'the listing’s rows': listing?.getAttribute('aria-rowcount') ?? 'none',
    'the header’s height': heightOf(header).toFixed(1),
    'where the listing starts': listing === null ? 'none' : (rect(listing).top - rect(pane).top).toFixed(1),
    'where the state’s name starts': name === undefined ? 'none' : rect(name).left.toFixed(1),
  }
}

/** What the page shows: each of `leaves`' views, and the results line. */
function look(leaves: readonly string[]): Look {
  const views = leaves.flatMap((leaf) =>
    Object.entries(lookOf(leaf)).map(([what, value]) => [`${leaf}: ${what}`, value]),
  )
  return Object.fromEntries([
    ...views,
    ['the results line', segments().join(' | ')],
    ['the results line’s height', heightOf(results()).toFixed(1)],
  ])
}

/**
 * Hand the worker's replies on one at a time, each for `gap` ms and two frames, until the returned function is called;
 * `handed` is called at each.
 */
function pace(ear: Ear, gap: number, handed: () => void): () => Promise<void> {
  let on = true
  const paced = (async () => {
    while (on) {
      const some = ear.kept().length > 0
      if (some) {
        await ear.release(() => true)
        handed()
      }
      await frames()
      if (some) await sleep(gap)
    }
  })()
  return async () => {
    on = false
    await paced
    await ear.release()
  }
}

/** Wait until `done`, a reply at a time: **EACH WAIT IS `until`'S ONE BOUND**, and a long recording takes several. */
async function hearing(ear: Ear, done: () => boolean, what: string): Promise<void> {
  while (!done()) {
    const heard = ear.heard.length
    await until(() => done() || ear.heard.length > heard, what)
  }
}

type Change = {
  readonly press: () => Promise<void>
  /** Whether `heard`, from the press on, has all that the change is to bring of `run`, the one it asks for. */
  readonly over: (heard: readonly Heard[], run: LegKey) => boolean
  /** Whether the run asked for takes the view part recorded, `SETTLE_MS` after its start. */
  readonly late?: boolean
  readonly gap?: number
  /** What has a third value, and the only one it has. */
  readonly let?: Readonly<Record<string, RegExp>>
}

/**
 * The run that the page asked for in `heard`. **OTHERS CAN BE RECORDING STILL**, whose replies are not the change's.
 */
function askedIn(heard: readonly Heard[]): LegKey {
  const want = requestsOf(heard, 'ensure-leg')[0]?.want
  if (want === undefined) throw new Error('the change asked for no run')
  const parsed = parseLine(want.view, want.flags)
  if (!parsed.ok) throw new Error(`the page asked for a line that is refused: ${want.flags}`)
  return parsed.key
}

/** Make `change` and hold every frame until it is over to what the page showed before it and shows after. */
async function hold(ear: Ear, leaves: readonly string[], name: string, change: Change): Promise<void> {
  await frames()
  const before = look(leaves)
  const from = ear.heard.length
  // A RUN SHORT ENOUGH IS TO TAKE THE VIEW WHOLE, however slow the machine is to hand it on. A wait of no length is let
  // be: the page has other timers of that delay.
  const settle = SETTLE_MS > 0 ? holdTimers(SETTLE_MS) : () => ({ held: 0, fired: 0 })
  const watch = everyFrame(() => look(leaves))
  ear.hold()
  /** How many frames had been read as each reply was handed on. */
  const readAt: number[] = []
  let stop = async () => {}
  try {
    await change.press()
    const run = askedIn(ear.heard.slice(from))
    if (change.late === true) {
      const first = (r: RunReply) => r.kind === 'frames' && r.key === run
      await until(() => ear.kept().some(first), 'the first steps of the run asked for')
      await ear.release(first)
      await frames()
      expect(settle().fired, 'precondition: the view waited for more').toBeGreaterThan(0)
      await frames()
    }
    stop = pace(ear, change.gap ?? GAP_MS, () => readAt.push(watch.seen.length))
    await hearing(ear, () => change.over(ear.heard.slice(from), run), 'the replies to the change')
    await ear.caughtUp()
    await until(() => ear.kept().length === 0, 'the last reply')
    for (let i = 0; i < 3; i++) await frames()
  } finally {
    if (change.late !== true) settle()
    await stop()
    watch.stop()
  }
  const after = look(leaves)
  expect(readAt, 'precondition: replies were handed on').not.toEqual([])
  expect(
    readAt.filter((n, i) => n <= (readAt[i - 1] ?? -1)),
    'precondition: a frame was read between each reply and the next',
  ).toEqual([])
  expect(after, 'precondition: the change is one a person sees').not.toEqual(before)
  for (const what of Object.keys(before)) {
    const seen = watch.seen.map((s) => s[what] ?? 'gone').filter((s, i, all) => s !== all[i - 1])
    const wanted = before[what] === after[what] ? [before[what]] : [before[what], after[what]]
    const third = change.let?.[what]
    // LET NO LONGER THAN IT IS NEEDED: one the page has stopped showing is to come off the change.
    if (third !== undefined)
      expect
        .soft(
          seen.some((s) => third.test(s)),
          `${name}: ${what}, the value let`,
        )
        .toBe(true)
    const held = seen.filter((s) => s === before[what] || s === after[what] || third?.test(s) !== true)
    expect.soft(held, `${name}: ${what}`).toEqual(wanted)
  }
}

/** Whether `run`'s recording has ended and a result has come since, both in `heard`. */
const recorded = (heard: readonly Heard[], run: LegKey): boolean => {
  const end = heard.findIndex(
    (h) => 'reply' in h && h.reply.kind === 'frames' && h.reply.key === run && h.reply.done !== null,
  )
  return end >= 0 && repliesOf(heard.slice(end), 'result').length > 0
}
/**
 * **AN ASM VIEW WHOSE arm64 LISTING IS ON ITS WAY HAS ITS BUTTONS OFF**, over the x86-64 run it still shows: that
 * listing has none, and a press could lead nowhere (`AsmPane.render`).
 */
const TO_ARM64 = {
  'asm-0: the buttons that are off': /^back to step 0, one step back, one step forward, to the end, play$/,
}
const written = (heard: readonly Heard[]): boolean => repliesOf(heard, 'llvm').length > 0
const listed = (heard: readonly Heard[]): boolean => repliesOf(heard, 'asm-listing').length > 0

/** A step line at the start of a run whose length is known. */
const AT_START = /^step 0 of [\d,]+$/

/**
 * Wait until `leaves`, views of `kind` at its default line, stand at the start of the run compiled since `from`, whole.
 */
async function atRest(ear: Ear, from: number, kind: FlagKind, leaves: readonly string[]): Promise<void> {
  const parsed = parseLine(kind, DEFAULT_LINE[kind])
  if (!parsed.ok) throw new Error('a default line is refused')
  const run = kind === 'llvm' ? parsed.rxm_key : parsed.key
  await hearing(ear, () => recorded(ear.heard.slice(from), run), 'precondition: the run')
  if (kind === 'llvm') await until(() => written(ear.heard.slice(from)), 'precondition: the IR')
  await ear.caughtUp()
  await until(
    () => steps(...leaves).every((s) => /^step 0 of [\d,]+\+?$/.test(s)),
    'precondition: the views at its start',
  )
  await until(stateIdle, 'precondition: the results')
  await frames()
}

const FIRST = { rxm: 'rxm-0', tm: 'tm-0', llvm: 'llvm-0', clif: 'clif-0', asm: 'asm-0' } as const

/** One choice in each group of the `⋯` of each kind of view, and a line typed in the box. */
const CHANGES: Readonly<Record<FlagKind, readonly (readonly [string, Change])[]>> = {
  rxm: [
    ['-O2 pressed', { press: () => pressLevel('rxm-0', '-O2'), over: recorded }],
    [
      'a line typed',
      {
        press: async () => {
          await typeFlags('rxm-0', '--opt dce')
          await userEvent.keyboard('{Enter}')
        },
        over: recorded,
      },
    ],
  ],
  tm: [
    ['-O2 pressed', { press: () => pressLevel('tm-0', '-O2'), over: recorded, gap: TM_GAP_MS }],
    [
      'binary pressed',
      { press: () => chooseEncoding('binary', { leaf: 'tm-0', wait: false }), over: recorded, gap: TM_GAP_MS },
    ],
    [
      'a width entered',
      { press: () => enterWidth('32', { leaf: 'tm-0', wait: false }), over: recorded, gap: TM_GAP_MS },
    ],
  ],
  llvm: [['-O2 pressed', { press: () => pressLevel('llvm-0', '-O2'), over: written }]],
  clif: [
    ['optimized pressed', { press: () => chooseListing('optimized', { leaf: 'clif-0', wait: false }), over: recorded }],
    ['-O2 pressed', { press: () => pressLevel('clif-0', '-O2'), over: recorded }],
  ],
  asm: [
    ['-O2 pressed', { press: () => pressLevel('asm-0', '-O2'), over: recorded }],
    ['as built pressed', { press: () => chooseListing('as-built', { leaf: 'asm-0', wait: false }), over: recorded }],
    [
      'arm64 pressed',
      { press: () => chooseTarget('arm64', { leaf: 'asm-0', wait: false }), over: listed, let: TO_ARM64 },
    ],
    ['x86-64 pressed', { press: () => chooseTarget('x86-64', { leaf: 'asm-0', wait: false }), over: recorded }],
  ],
}

beforeEach(async () => {
  await page.viewport(1600, 1200)
})

const KINDS = Object.keys(CHANGES) as FlagKind[]
const alone = (kind: FlagKind): LayoutNode => sourceBeside(FIRST[kind], kind)
const beside = (kind: FlagKind): LayoutNode => splitLeaf(alone(kind), FIRST[kind], 'row', 'pane-7', kind)

describe.each(KINDS)('a change of the flags of a view of %s', (kind) => {
  it.each([
    ['alone', [FIRST[kind]], alone(kind)],
    ['beside another', [FIRST[kind], 'pane-7'], beside(kind)],
  ] as const)(
    'shows nothing in between, %s',
    async (_, leaves, tree) => {
      const ear = hearMount()
      await open({}, { tree, focused: FIRST[kind] })
      await atRest(ear, 0, kind, leaves)
      for (const [name, change] of CHANGES[kind]) {
        const from = ear.heard.length
        await hold(ear, leaves, name, change)
        const heard = ear.heard.slice(from)
        expect.soft(requestsOf(heard, 'ensure-leg'), `precondition, ${name}: a run was asked for`).toHaveLength(1)
        if (name === 'arm64 pressed') expect(onArm64(FIRST[kind]), 'precondition: the listing').toBe(true)
        else expect(stepTextOf(FIRST[kind]), `precondition, ${name}: the run`).toMatch(AT_START)
      }
    },
    60_000,
  )
})

/**
 * **A RUN THAT GOES ON RECORDING ONCE ITS VIEW HAS IT** moves nothing either: not as its steps come, and not at its
 * end. A TM and an rxm view have the run's length from the start.
 */
describe('a run that takes its view part recorded', () => {
  /** A clif or asm run's length is not known until its recording ends, and its line goes without it till then. */
  const NO_LENGTH = { 'the step line': /^step 0$/ }
  const LOOP_200 = LOOP_SHORT.replace('600', '200')
  it.each([
    ['tm', 'short of the step cap', null, () => chooseEncoding('binary', { wait: false }), /^step 0 of 12,976$/, {}],
    ['tm', 'past the step cap', EXAMPLE, () => chooseEncoding('binary', { wait: false }), /^step 0 of 2,000\+$/, {}],
    ['rxm', 'past the step cap', EXAMPLE, () => pressLevel('rxm-0', '-O2'), /^step 0 of 2,000\+$/, {}],
    ['clif', 'of a long loop', LOOP_200, () => chooseListing('optimized', { wait: false }), AT_START, NO_LENGTH],
    [
      'asm',
      'of a long loop',
      LOOP_200,
      () => chooseListing('optimized', { leaf: 'asm-0', wait: false }),
      AT_START,
      NO_LENGTH,
    ],
  ] as const)(
    'in a view of %s, %s',
    async (kind, _, program, press, line, third) => {
      if (program === EXAMPLE) {
        const capped = capSessionWorkers()
        onTestFinished(() => capped.restore())
      }
      const ear = hearMount()
      const leaves = [FIRST[kind], 'pane-7']
      const view = await open({}, { tree: beside(kind), focused: FIRST[kind] })
      await atRest(ear, 0, kind, leaves)
      if (program !== null) {
        const typed = ear.heard.length
        retype(view, program)
        await atRest(ear, typed, kind, leaves)
      }
      const from = ear.heard.length
      const lets = Object.entries(third).map(([what, value]) => [`${FIRST[kind]}: ${what}`, value])
      const change = { press, over: recorded, late: true, gap: TM_GAP_MS, let: Object.fromEntries(lets) }
      await hold(ear, leaves, 'the press', change)
      const chunks = repliesOf(ear.heard.slice(from), 'frames')
      expect(chunks.length, 'precondition: the recording went on').toBeGreaterThan(2)
      expect(stepTextOf(FIRST[kind])).toMatch(line)
    },
    60_000,
  )
})
