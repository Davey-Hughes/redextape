import { beforeEach, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { FIRST_LOAD } from '../../src/examples'
import { splitLeaf } from '../../src/layout'
import { SETTLE_MS } from '../../src/view-legs'
import { requestsOf } from './clif-fixture'
import {
  chooseEncoding,
  controlIn,
  controlName,
  everyFrame,
  fourViews,
  frames,
  holdTimers,
  lineOf,
  linkAt,
  mounted,
  paneByLeaf,
  pressToggle,
  resultsText,
  retype,
  segments,
  sourceBeside,
  stateIdle,
  stepOfLine,
  stepTextOf,
  until,
} from './harness'
import {
  AS_BUILT,
  hearMount,
  O0,
  O2,
  OPTIMIZED,
  open,
  playOf,
  pressLevel,
  rxmStepsLinked,
  SPEED,
  steps,
  TWO_CLIF,
  TWO_RXM,
  toEndOf,
  typeFlags,
} from './own-flags-fixture'

/**
 * **WHAT A VIEW SHOWS WHILE THE RUN AT ITS FLAGS IS STILL TO ANSWER, AND ONCE IT HAS**, with other views of its kind at
 * other runs beside it. `own-flags.test.ts` has what such views show at rest.
 */

/** The program's last call at its bracket, which every run has rows of: the name alone has none. */
const CALL = FIRST_LOAD.text.lastIndexOf('(5)')

const stepOf = (leaf: string) => stepOfLine(stepTextOf(leaf))
/** The length of the run `leaf`'s view shows, as its step line has it. */
const lengthOf = (leaf: string) => / of (\d+)$/.exec(stepTextOf(leaf))?.[1]
/** The worker's answer to `runs` runs asked for, kept by `ear`: an llvm run's is its listing. */
const answered = (ear: ReturnType<typeof hearMount>, runs = 1) =>
  until(
    () => ear.kept().filter((r) => r.kind === 'leg-ready' || r.kind === 'llvm-listing').length === runs,
    'the worker to answer',
  )

beforeEach(async () => {
  await page.viewport(1600, 1200)
})

describe('two views put back while a run of theirs is unanswered', () => {
  /**
   * **THE PAGE KEEPS AN RXM AND A TM RUN OF ITS OWN**, the first view's, so one run is asked for; it keeps no llvm run,
   * so two are. An llvm view brings back the module it listed, whose rows a link marks with no run.
   */
  it.each([
    ['rxm', 'rxm-0', '-O2', fourViews(), 1, [true, false]],
    ['tm', 'tm-0', '--encoding binary', fourViews(), 1, [true, false]],
    ['llvm', 'llvm-0', '-O2', sourceBeside('llvm-0', 'llvm'), 2, [true, true]],
  ] as const)(
    'both mark a pinned construct’s rows of %s once it answers',
    async (kind, first, line, tree, runs, held) => {
      const ear = hearMount()
      const view = await open(
        { 'pane-7': [kind, line] },
        { tree: splitLeaf(tree, first, 'row', 'pane-7', kind), focused: first },
      )
      const marked = () => [first, 'pane-7'].map((leaf) => paneByLeaf(leaf).querySelector('.is-linked') !== null)
      // A RUN'S FIRST FRAME SCROLLS ITS LISTING TO WHERE IT IS, off the rows of a link made before it came: before the
      // case has seen them in both views, or after, as it hides the views, which then come back scrolled there.
      await until(() => steps(first, 'pane-7').every((s) => s.startsWith('step 0 of ')), 'precondition: both runs')
      linkAt(view, CALL)
      await until(() => marked().every(Boolean), 'precondition: the rows in both')
      await pressToggle(kind)
      await until(() => !mounted().includes('pane-7'), 'the two hidden')
      ear.hold()
      try {
        await pressToggle(kind)
        await until(() => mounted().includes('pane-7'), 'the two back')
        await answered(ear, runs)
        await frames()
        expect(marked(), 'the rows marked while the worker’s answer is held').toEqual(held)
      } finally {
        await ear.release()
      }
      await until(() => steps(first, 'pane-7').every((s) => s.startsWith('step 0 of ')), 'both views’ runs')
      await until(() => marked().every(Boolean), 'the rows in both')
    },
  )
})

describe('a view that shows one run while it waits for another', () => {
  /** **AT ONE STEP A SECOND**, so that the run left plays on for as long as the presses take. */
  it('starts the new one as it was pressed there, with a view beside it pressed otherwise and a third playing', async () => {
    const ear = hearMount()
    const tree = splitLeaf(TWO_RXM, 'pane-7', 'column', 'pane-8', 'rxm')
    await open({ 'pane-8': ['rxm', '--opt=dce'] }, { tree, speed: 1 })
    await until(() => stepOf('pane-8') === 0, 'precondition: the third view’s run')
    const third = lengthOf('pane-8')
    await userEvent.click(playOf('pane-8'))
    const peer = everyFrame(() => stepOf('pane-8'))
    ear.hold()
    try {
      await pressLevel('rxm-0', '-O2')
      await pressLevel('pane-7', '-O1')
      await answered(ear, 2)
      expect([lengthOf('rxm-0'), lengthOf('pane-7')], 'precondition: both on the run they leave').toEqual(['84', '84'])
      await userEvent.click(toEndOf('rxm-0'))
      expect(stepTextOf('rxm-0'), 'the press waits').toBe(O0)
      await userEvent.click(playOf('pane-7'))
    } finally {
      await ear.release()
    }
    await until(() => stepTextOf('rxm-0') === 'step 57 of 57', 'the run at -O2, at its end')
    await until(() => lengthOf('pane-7') !== '84' && stepOf('pane-7') >= 1, 'the run at -O1, played from its start')
    const to = stepOf('pane-8') + 1
    await until(() => stepOf('pane-8') >= to, 'the third view’s run to go on')
    peer.stop()
    expect(['rxm-0', 'pane-7', 'pane-8'].map((leaf) => controlName(playOf(leaf)))).toEqual(['play', 'pause', 'pause'])
    expect(peer.seen, 'the third view, never back').toEqual([...peer.seen].sort((a, b) => a - b))
    expect(lengthOf('pane-8')).toBe(third)
  })

  /** Its new run stands at its start, and it still shows a step of the old. **THE WAIT IS HELD OPEN**, not raced. */
  it('has no step in a link made then, though its new run has begun', async () => {
    const ear = hearMount()
    await open({}, { tree: TWO_RXM })
    await until(() => steps('rxm-0', 'pane-7').join() === [O0, O0].join(), 'precondition: both at -O0')
    for (let i = 0; i < 3; i++) controlIn(paneByLeaf('pane-7'), '▶')?.click()
    const settle = holdTimers(SETTLE_MS)
    let held = 0
    ear.hold()
    try {
      await pressLevel('rxm-0', '-O2')
      await answered(ear)
      expect(await rxmStepsLinked(), 'before it answers').toEqual({ rxm: undefined, steps: { 'pane-7': 3 } })
      await ear.release((r) => r.kind === 'leg-ready')
      await frames()
      expect(stepTextOf('rxm-0'), 'precondition: the old run on screen').toBe('step 3 of 84')
      expect(await rxmStepsLinked(), 'once it has begun').toEqual({ rxm: undefined, steps: { 'pane-7': 3 } })
    } finally {
      held = settle().held
      await ear.release()
    }
    expect(held, 'precondition: the wait was held').toBeGreaterThan(0)
    await until(() => stepTextOf('rxm-0') === O2, 'the run at -O2')
    expect(await rxmStepsLinked()).toEqual({ rxm: 0, steps: { 'pane-7': 3 } })
  })

  it('goes to the last of two choices made before an answer, and never shows the first', async () => {
    const ear = hearMount()
    await open({ 'tm-0': ['tm', '--encoding binary'] })
    await until(() => stepOf('tm-0') === 0, 'precondition: the binary run')
    const was = stepTextOf('tm-0')
    const from = ear.heard.length
    const texts = everyFrame(() => stepTextOf('tm-0'))
    ear.hold()
    try {
      await chooseEncoding('unary', { wait: false })
      await answered(ear)
      await chooseEncoding('symbolic', { wait: false })
      await answered(ear, 2)
    } finally {
      await ear.release()
    }
    await until(() => stepTextOf('tm-0') !== was, 'the run chosen last')
    await until(() => /^TM 15 · [\d,]+ transitions$/.test(segments()[2] ?? ''), 'its result, which has no width')
    await frames()
    texts.stop()
    expect(texts.seen.filter((s, i) => s !== texts.seen[i - 1])).toEqual([was, stepTextOf('tm-0')])
    const dropped = requestsOf(ear.heard.slice(from), 'drop-leg').map(({ key }) => key.split(':')[2])
    expect(dropped.toSorted()).toEqual(['binary', 'unary'])
  })

  it('leaves the old run playing on, from its step, in a view that stays', async () => {
    await open({}, { tree: TWO_RXM, speed: 4 })
    await until(() => steps('rxm-0', 'pane-7').join() === [O0, O0].join(), 'precondition: both at -O0')
    await userEvent.click(playOf('rxm-0'))
    await until(() => stepOf('rxm-0') >= 2, 'precondition: the run plays')
    const stays = everyFrame(() => stepTextOf('rxm-0'))
    await pressLevel('pane-7', '-O2')
    await until(() => lengthOf('pane-7') === '57', 'the run at -O2')
    const to = stepOf('rxm-0') + 2
    await until(() => stepOf('rxm-0') >= to, 'the run left to go on')
    stays.stop()
    const seen = stays.seen.map(stepOfLine)
    expect(seen).toEqual([...seen].sort((a, b) => a - b))
    expect(new Set(stays.seen.map((s) => s.replace(/^step \d+/, '')))).toEqual(new Set([' of 84']))
    expect(controlName(playOf('rxm-0'))).toBe('pause')
  })
})

/** Of an edit to a program whose listings have other lengths, so that a view's rows say which program it shows. */
it('an edit keeps both clif views drawn, each until its own new listing', async () => {
  const view = await open({ 'pane-7': ['clif', SPEED] }, { tree: TWO_CLIF, focused: 'clif-0' })
  const both = ['clif-0', 'pane-7']
  await until(() => steps(...both).join() === [AS_BUILT, OPTIMIZED].join(), 'precondition: the two runs')
  /** How many rows the listing has, and with it any of: none drawn, a notice over them, or a step line with no step. */
  const drawn = (leaf: string): string => {
    const pane = paneByLeaf(leaf)
    const rows = pane.querySelector('.clif-listing')?.getAttribute('aria-rowcount')
    const notice = pane.querySelector('.clif-notice')?.getClientRects().length ?? 0
    const amiss = [
      pane.querySelector('.clif-row') === null ? 'none drawn' : '',
      notice > 0 ? 'a notice' : '',
      /^step 0\b/.test(stepTextOf(leaf)) ? '' : `the line “${stepTextOf(leaf)}”`,
    ]
    return [rows, ...amiss.filter((s) => s !== '')].join(', ')
  }
  const was = both.map(drawn)
  const frame = both.map((leaf) => everyFrame(() => drawn(leaf)))
  retype(view, 'fn f(n) { if n == 0 { 1 } else { n * f(n - 1) } } f(4) + f(3)')
  await until(
    () =>
      stateIdle() && steps(...both).every((s, i) => /^step 0 of \d+$/.test(s) && drawn(both[i] as string) !== was[i]),
    'both at rest on the new program',
  )
  await frames()
  for (const watched of frame) watched.stop()
  const now = both.map(drawn)
  expect(new Set([...was, ...now]).size, 'precondition: four listings').toBe(4)
  expect(frame.map(({ seen }) => seen.filter((s, i) => s !== seen[i - 1]))).toEqual([
    [was[0], now[0]],
    [was[1], now[1]],
  ])
})

it('flags changed while the source does not compile are used by the next compile', async () => {
  const ear = hearMount()
  const view = await open({})
  await until(() => stepTextOf('rxm-0') === O0, 'precondition: the run at -O0')
  retype(view, 'let x = ;')
  await until(() => resultsText().includes('not compiled'), 'the program refused')
  const from = ear.heard.length
  await typeFlags('rxm-0', '-O2')
  await userEvent.keyboard('{Enter}')
  expect(lineOf('rxm-0')).toBe('-O2')
  retype(view, FIRST_LOAD.text)
  await until(() => stateIdle() && stepTextOf('rxm-0') === O2, 'the run at -O2')
  const heard = ear.heard.slice(from)
  const legs = requestsOf(heard, 'compile').flatMap((compile) => compile.legs)
  expect(legs.filter((want) => want.view === 'rxm').map((want) => want.flags)).toEqual(['-O2'])
  expect(requestsOf(heard, 'ensure-leg'), 'and nothing was asked for before it').toEqual([])
})
