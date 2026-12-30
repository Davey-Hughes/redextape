import { afterAll, beforeEach, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { FIRST_LOAD } from '../../src/examples'
import { defaultArrangement, splitLeaf } from '../../src/layout'
import type { LegWant } from '../../src/protocol'
import { parseLine } from '../../src/view-flags'
import { hearSessionWorkers, requestsOf } from './clif-fixture'
import { mount, pickExample } from './examples-fixture'
import {
  centreOf,
  chooseEncoding,
  chooseListing,
  fourViews,
  host,
  leafKind,
  lineOf,
  listingShown,
  mounted,
  paneByLeaf,
  pickBinding,
  pressToggle,
  rect,
  retype,
  scrollHeldAt,
  segments,
  sourceBeside,
  splitVia,
  stateIdle,
  stepOfLine,
  stepTextOf,
  undoButton,
  until,
  widthShown,
} from './harness'
import {
  AS_BUILT,
  flagsInput,
  forward,
  hearMount,
  LLVM_O0,
  LLVM_O2,
  linkMade,
  NO_TM,
  O0,
  O2,
  OPTIMIZED,
  open,
  pressLevel,
  rxmSegments,
  rxmStepsLinked,
  SPEED,
  steps,
  TWO_CLIF,
  TWO_RXM,
  tmSegments,
  typeFlags,
  UNARY,
  UNARY_RUN,
} from './own-flags-fixture'

/**
 * **EACH VIEW BUT A λ ONE RUNS ITS OWN LINE**, so two views of a kind can show two runs: the line stored for it, which
 * a case mounts the page on, or the one its flags box or its `⋯` gives it. The asm views' cases are
 * `own-flags-asm.test.ts`'s, and those of a kind with no view on screen `own-flags-page-run.test.ts`'s.
 */

const ear = hearSessionWorkers()
afterAll(() => ear.restore())
beforeEach(async () => {
  await page.viewport(1600, 1200)
})

/** The listing of `leaf`'s rxm or clif view, and its rows drawn, which are a few more than are in view. */
const listing = (leaf: string) =>
  paneByLeaf(leaf).querySelector<HTMLElement>('.rxm-listing, .clif-listing') as HTMLElement
const rowsOf = (leaf: string) => [...listing(leaf).querySelectorAll<HTMLElement>('.rxm-row, .clif-row')]
const pcOf = (row: HTMLElement) => row.querySelector('.rxm-pc')?.textContent
const rowAt = (leaf: string, pc: string) => rowsOf(leaf).find((row) => pcOf(row) === pc)
/** Whether `leaf`'s listing shows a row of `pc` whole. */
const inView = (leaf: string, pc: string): boolean => {
  const box = listing(leaf).getBoundingClientRect()
  return rowsOf(leaf)
    .filter((row) => pcOf(row) === pc)
    .map((row) => row.getBoundingClientRect())
    .some((row) => row.top >= box.top && row.bottom <= box.bottom)
}
/** The instructions whose rows `leaf`'s listing marks as linked. */
const linked = (leaf: string) => [
  ...new Set(rowsOf(leaf).flatMap((row) => (row.matches('.is-linked') ? [pcOf(row)] : []))),
]

describe('two views of a kind at two lines', () => {
  it('show an rxm run at -O0 and one at -O2, each with its own step', async () => {
    await open({ 'pane-7': ['rxm', '-O2'] }, { tree: TWO_RXM })
    await until(() => stepTextOf('pane-7') === O2, 'the run at -O2')
    expect(stepTextOf('rxm-0')).toBe(O0)
    expect(rxmSegments()).toEqual([
      expect.stringMatching(/^rxm \(-O0\) 15 · 84 /),
      expect.stringMatching(/^rxm \(-O2\) 15 · 57 /),
    ])
    forward('rxm-0')
    forward('rxm-0')
    expect(steps('rxm-0', 'pane-7')).toEqual(['step 2 of 84', O2])
    forward('pane-7')
    expect(steps('rxm-0', 'pane-7')).toEqual(['step 2 of 84', 'step 1 of 57'])
  })

  it('show a unary, a binary and a symbolic TM, which each step on their own', async () => {
    const two = splitLeaf(fourViews(), 'tm-0', 'row', 'pane-7', 'tm')
    const tree = splitLeaf(two, 'pane-7', 'column', 'pane-8', 'tm')
    await open({ 'tm-0': ['tm', '--encoding unary'], 'pane-7': ['tm', '--encoding binary'] }, { tree })
    await until(() => tmSegments().length === 3, 'three TM runs')
    const leaves = ['tm-0', 'pane-7', 'pane-8']
    const at = () => steps(...leaves).map(stepOfLine)
    await until(() => at().every((step) => step === 0), 'each at its start')
    const cells = leaves.map((leaf) => host(leaf)?.querySelector('.tape')?.textContent)
    expect(new Set(cells).size, 'three machines').toBe(3)
    forward('tm-0')
    expect(at()).toEqual([1, 0, 0])
    forward('pane-7')
    forward('pane-7')
    expect(at()).toEqual([1, 2, 0])
    for (let i = 0; i < 3; i++) forward('pane-8')
    expect(at()).toEqual([1, 2, 3])
  })

  it('show an llvm run at -O0 and one at -O2, each with its own step', async () => {
    const tree = splitLeaf(sourceBeside('llvm-0', 'llvm'), 'llvm-0', 'row', 'pane-7', 'llvm')
    await open({ 'pane-7': ['llvm', '-O2'] }, { tree, focused: 'llvm-0' })
    await until(() => steps('llvm-0', 'pane-7').join() === [LLVM_O0, LLVM_O2].join(), 'the two runs')
    const results = () => segments().filter((s) => s.startsWith('llvm'))
    await until(() => results().length === 2, 'a result of each')
    expect(results()).toEqual([
      expect.stringMatching(/^llvm \(-O0\) 15 · 305 /),
      expect.stringMatching(/^llvm \(-O2\) 15 · 222 /),
    ])
    forward('llvm-0')
    forward('llvm-0')
    expect(steps('llvm-0', 'pane-7'), 'the setup, and a step more').toEqual(['step 8 of 305', LLVM_O2])
    forward('pane-7')
    expect(steps('llvm-0', 'pane-7'), 'the other’s setup').toEqual(['step 8 of 305', 'step 7 of 222'])
  })

  it('show a clif listing as built and one optimized, which each step on their own', async () => {
    await open({ 'pane-7': ['clif', SPEED] }, { tree: TWO_CLIF, focused: 'clif-0' })
    await until(() => steps('clif-0', 'pane-7').join() === [AS_BUILT, OPTIMIZED].join(), 'the two runs')
    await until(() => segments().filter((s) => s.startsWith('clif')).length === 2, 'a result of each')
    forward('clif-0')
    forward('clif-0')
    expect(steps('clif-0', 'pane-7')).toEqual(['step 2 of 183', OPTIMIZED])
    forward('pane-7')
    expect(steps('clif-0', 'pane-7')).toEqual(['step 2 of 183', 'step 1 of 134'])
  })

  it('mark a construct clicked in one clif view in the other, whose program is another, and scroll it there', async () => {
    await page.viewport(1600, 800)
    await open({ 'pane-7': ['clif', '-O2'] }, { tree: TWO_CLIF, focused: 'clif-0' })
    await until(() => steps('clif-0', 'pane-7').every((s) => s.startsWith('step 0 of ')), 'the two runs')
    // The call: pc22 of the program at -O0, and pc15 and pc16 of the one at -O2.
    expect(inView('pane-7', 'pc15'), 'precondition: the call is out of view at -O2').toBe(false)
    await until(() => scrollHeldAt(listing('clif-0'), 480) && inView('clif-0', 'pc22'), 'the call in view at -O0')
    await userEvent.click(rowAt('clif-0', 'pc22') as HTMLElement)
    await until(() => linked('pane-7').length === 2, 'the view at -O2 to mark the call')
    expect([linked('clif-0'), linked('pane-7')]).toEqual([['pc22'], ['pc15', 'pc16']])
    expect(inView('pane-7', 'pc15')).toBe(true)
  })

  it('mark a construct clicked in one of them in both, and the other scrolls to it', async () => {
    await page.viewport(1600, 600)
    await open({ 'pane-7': ['rxm', '-O2'] }, { tree: TWO_RXM })
    await until(() => stepTextOf('pane-7') === O2, 'the run at -O2')
    await until(() => scrollHeldAt(listing('pane-7'), 1e6) && scrollHeldAt(listing('rxm-0'), 72), 'both scrolled')
    await until(() => inView('rxm-0', 'pc4') && !inView('pane-7', 'pc3'), 'precondition: pc3 out of view at -O2')
    const { scrollTop } = listing('rxm-0')
    await userEvent.click(rowAt('rxm-0', 'pc4') as HTMLElement)
    await until(() => linked('pane-7').length > 0, 'the view at -O2 to mark the construct')
    expect([linked('rxm-0'), linked('pane-7')]).toEqual([['pc4'], ['pc3']])
    expect(inView('pane-7', 'pc3')).toBe(true)
    expect(listing('rxm-0').scrollTop, 'and the view clicked stays put').toBe(scrollTop)
  })

  it('are each run anew by an edit', async () => {
    const view = await open({ 'pane-7': ['rxm', '-O2'] }, { tree: TWO_RXM })
    await until(() => stepTextOf('pane-7') === O2, 'precondition: the run at -O2')
    const from = ear.heard.length
    retype(view, FIRST_LOAD.text.replace('sum_to(5)', 'sum_to(6)'))
    await until(() => stateIdle() && rxmSegments().length === 2 && rxmSegments().every((s) => / 21 · /.test(s)), 'both')
    const legs = requestsOf(ear.heard.slice(from), 'compile').at(-1)?.legs ?? []
    expect(legs.filter((want) => want.view === 'rxm').map((want) => want.flags)).toEqual(['', '-O2'])
    const [first, second] = steps('rxm-0', 'pane-7')
    expect(first).toMatch(/^step 0 of \d+$/)
    expect(second).toMatch(/^step 0 of \d+$/)
    expect(second).not.toBe(first)
    expect([first, second]).not.toContain(O0)
  })
})

it('an llvm view at -O2 needs no rxm view', async () => {
  const from = ear.heard.length
  await open({ 'llvm-0': ['llvm', '-O2'] }, { tree: sourceBeside('llvm-0', 'llvm'), focused: 'llvm-0' })
  await until(() => stepTextOf('llvm-0') === LLVM_O2, 'the run at -O2')
  const legs = requestsOf(ear.heard.slice(from), 'compile').flatMap((compile) => compile.legs)
  const flagsOf = (view: LegWant['view']) => legs.filter((want) => want.view === view).map((want) => want.flags)
  expect(flagsOf('llvm')).toEqual(['-O2'])
  expect(flagsOf('rxm'), 'the page’s own rxm run, at the default').toEqual([''])
  await until(() => segments().some((s) => s.startsWith('llvm')), 'the llvm run’s result')
  expect(segments().filter((s) => /^(rxm|llvm)/.test(s))).toEqual([
    expect.stringMatching(/^rxm 15 · 84 /),
    expect.stringMatching(/^llvm 15 · 222 /),
  ])
})

describe('a view’s flags box and its ⋯', () => {
  it('change that view alone, compiling nothing, and the line is stored', async () => {
    await open({}, { tree: TWO_RXM })
    await until(() => steps('rxm-0', 'pane-7').join() === [O0, O0].join(), 'precondition: both at -O0')
    forward('rxm-0')
    const from = ear.heard.length
    await typeFlags('pane-7', '-O2')
    await userEvent.keyboard('{Enter}')
    await until(() => stepTextOf('pane-7') === O2, 'the run at -O2')
    expect([stepTextOf('rxm-0'), flagsInput('rxm-0').value]).toEqual(['step 1 of 84', ''])
    expect([lineOf('rxm-0'), lineOf('pane-7')]).toEqual([undefined, '-O2'])
    await pressLevel('pane-7', '-O2')
    await until(() => stepTextOf('pane-7').endsWith('of 84'), 'the default’s run at a second press')
    expect([flagsInput('pane-7').value, lineOf('pane-7')]).toEqual(['', ''])
    expect(requestsOf(ear.heard.slice(from), 'compile')).toEqual([])
  })

  it('stand on the title’s row, after the strip and before ✕, on screen as for Tab', async () => {
    await open({})
    const header = paneByLeaf('rxm-0').querySelector(':scope > .view-header') as HTMLElement
    const part = (selector: string) => header.querySelector(selector) as HTMLElement
    const [title, speed, box] = [part('button.view-title'), part('.controls select.speed'), flagsInput('rxm-0')]
    const [more, close] = [part('button.view-more'), part('button.view-close')]
    for (const el of [speed, box, more, close]) expect(Math.abs(centreOf(el) - centreOf(title))).toBeLessThan(1)
    expect(rect(box).left).toBeGreaterThan(rect(speed).right)
    const gap = Number.parseFloat(getComputedStyle(part('.view-actions')).columnGap)
    expect(rect(more).left - rect(part('.flags-box')).right, 'the actions’ own gap').toBeCloseTo(gap, 0)
    title.focus()
    const stops: (Element | null)[] = []
    while (stops.length < 20 && document.activeElement !== close) {
      await userEvent.tab()
      stops.push(document.activeElement)
    }
    expect(stops.slice(-4)).toEqual([speed, box, more, close])
    expect(stops.slice(0, -4).map((el) => el?.closest('.controls') !== null)).not.toContain(false)
    await userEvent.tab({ shift: true })
    await userEvent.tab({ shift: true })
    expect(document.activeElement).toBe(box)
  })

  it('are an llvm view’s too, for its IR and its run', async () => {
    await open({}, { tree: splitLeaf(sourceBeside('llvm-0', 'llvm'), 'llvm-0', 'row', 'rxm-0', 'rxm') })
    await until(() => steps('rxm-0', 'llvm-0').join() === [O0, LLVM_O0].join(), 'precondition: both at -O0')
    await pressLevel('llvm-0', '-O2')
    await until(() => stepTextOf('llvm-0') === LLVM_O2, 'the run at -O2')
    expect([stepTextOf('rxm-0'), flagsInput('llvm-0').value, lineOf('llvm-0')]).toEqual([O0, '-O2', '-O2'])
  })

  it('are a clif view’s too, for its listing and its run', async () => {
    await open({}, { tree: TWO_CLIF, focused: 'clif-0' })
    await until(() => steps('clif-0', 'pane-7').join() === [AS_BUILT, AS_BUILT].join(), 'precondition: both as built')
    const from = ear.heard.length
    await chooseListing('optimized', { leaf: 'pane-7' })
    await until(() => stepTextOf('pane-7') === OPTIMIZED, 'the optimized run')
    expect([stepTextOf('clif-0'), listingShown('clif-0'), flagsInput('clif-0').value]).toEqual([
      AS_BUILT,
      'as-built',
      '',
    ])
    expect([lineOf('clif-0'), lineOf('pane-7'), flagsInput('pane-7').value]).toEqual([undefined, SPEED, SPEED])
    await typeFlags('clif-0', '-O2')
    await userEvent.keyboard('{Enter}')
    const runAtO2 = () => /^step 0 of \d+$/.test(stepTextOf('clif-0')) && stepTextOf('clif-0') !== AS_BUILT
    await until(runAtO2, 'the run at -O2')
    expect([listingShown('clif-0'), stepTextOf('pane-7')], 'optimized as well, of another program').toEqual([
      'optimized',
      OPTIMIZED,
    ])
    expect(stepTextOf('clif-0')).not.toBe(OPTIMIZED)
    expect(requestsOf(ear.heard.slice(from), 'compile')).toEqual([])
  })

  it('are none in a λ view', async () => {
    await open({}, { tree: defaultArrangement(['source', 'lambda'], 'wide') })
    expect(mounted().map(leafKind)).toEqual(expect.arrayContaining(['lambda']))
    expect(document.querySelectorAll('.flags-box, .view-menu-group[aria-label="optimization"]')).toHaveLength(0)
  })

  it('show the line in force in a view put back since it changed', async () => {
    await open({ 'tm-0': ['tm', UNARY] })
    await pressToggle('tm')
    await until(() => !mounted().includes('tm-0'), 'the TM view hidden')
    await pickExample('sum-to')
    await pressToggle('tm')
    await until(() => mounted().includes('tm-0'), 'the TM view back')
    expect([flagsInput('tm-0').value, widthShown()]).toEqual(['--encoding unary', 'auto'])
  })

  it('say the whole line in the box’s tooltip after a choice in ⋯, an undo and a reload', async () => {
    const said = () => flagsInput('tm-0').title.split('\n')[0]
    const pinned = '--encoding unary --field-width 64'
    await open({ 'tm-0': ['tm', pinned] })
    expect(said()).toBe(pinned)
    await pickExample('fact')
    expect(said(), 'an example picked').toBe('--encoding unary')
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(said(), 'its undo').toBe(pinned)
    await chooseEncoding('binary')
    const chosen = '--encoding binary --field-width 64'
    expect(said(), 'a choice in ⋯').toBe(chosen)
    await mount()
    expect(said(), 'a reload').toBe(chosen)
  })

  /** Its box loses the focus as the view goes, and applies: to a view that is not there any more. */
  it('drop what is typed for a view as it closes', async () => {
    await open({ 'rxm-0': ['rxm', '-O1'] })
    await typeFlags('rxm-0', '-O2')
    paneByLeaf('rxm-0').querySelector<HTMLElement>('.view-close')?.click()
    await until(() => !mounted().includes('rxm-0'), 'the rxm view closed')
    await until(() => rxmSegments().some((s) => / 15 · 84 /.test(s)), 'the default’s run')
    expect(lineOf('rxm-0')).toBeUndefined()
    await pressToggle('rxm')
    await until(() => mounted().includes('rxm-0'), 'the rxm view back')
    expect(flagsInput('rxm-0').value).toBe('')
  })
})

it('a link made while one of two rxm views waits for its run has the step of the other alone', async () => {
  const own = hearMount()
  await open({ 'rxm-0': ['rxm', '-O2'] })
  await until(() => stepTextOf('rxm-0') === O2, 'precondition: the run at -O2')
  for (let i = 0; i < 3; i++) forward('rxm-0')
  expect(stepTextOf('rxm-0')).toBe('step 3 of 57')
  own.hold()
  try {
    pickBinding('tm-0', 'rxm')
    await until(() => leafKind('tm-0') === 'rxm', 'the TM view as an rxm view')
    await until(() => own.kept().some((r) => r.kind === 'leg-ready'), 'the worker to answer its run')
    expect(await rxmStepsLinked()).toEqual({ rxm: 3, steps: undefined })
  } finally {
    await own.release()
  }
  await until(() => stepTextOf('tm-0') === O0, 'its run at -O0')
  expect(await rxmStepsLinked()).toEqual({ rxm: 3, steps: { 'tm-0': 0 } })
})

describe('a view switched to another kind', () => {
  it('keeps its old kind’s line for when it is back, and starts the new kind at its default', async () => {
    await open({ 'tm-0': ['tm', UNARY], 'rxm-0': ['rxm', '-O2'] })
    await until(() => stepTextOf('rxm-0') === O2, 'precondition: the peer at -O2')
    pickBinding('tm-0', 'rxm')
    await until(() => leafKind('tm-0') === 'rxm', 'the TM view as an rxm view')
    expect(stepTextOf('tm-0'), 'never the peer’s run').not.toContain('of 57')
    await until(() => stepTextOf('tm-0') === O0, 'its run at -O0')
    expect(stepTextOf('rxm-0')).toBe(O2)
    expect((await linkMade()).workspace.flags, 'a link has none of it').toEqual({
      'rxm-0': { kind: 'rxm', line: '-O2' },
    })
    pickBinding('tm-0', 'tm')
    await until(() => stateIdle() && tmSegments().some((s) => UNARY_RUN.test(s)), 'the TM run it had')
    expect([lineOf('tm-0'), lineOf('rxm-0')]).toEqual([UNARY, '-O2'])
    expect(stepTextOf('rxm-0')).toBe(O2)
  })

  it('keeps its old kind’s line beside a clif view, and starts as a clif view as built', async () => {
    await open({ 'rxm-0': ['rxm', '-O2'], 'clif-0': ['clif', SPEED] }, { tree: NO_TM, focused: 'clif-0' })
    await until(() => steps('rxm-0', 'clif-0').join() === [O2, OPTIMIZED].join(), 'precondition: the two runs')
    pickBinding('rxm-0', 'clif')
    await until(() => leafKind('rxm-0') === 'clif', 'the rxm view as a clif view')
    expect(stepTextOf('rxm-0'), 'never the peer’s run').not.toContain('of 134')
    await until(() => stepTextOf('rxm-0') === AS_BUILT, 'its run as built')
    expect(stepTextOf('clif-0')).toBe(OPTIMIZED)
    pickBinding('rxm-0', 'rxm')
    await until(() => stepTextOf('rxm-0') === O2, 'the rxm run it had')
    expect([lineOf('rxm-0'), lineOf('clif-0')]).toEqual(['-O2', SPEED])
  })
})

/** **THE REFUSED RXM VIEW IS NOT THE FIRST**: the page's own run would name the first's key, with a line of its own. */
it('the page posts no line that the worker would refuse', async () => {
  const from = ear.heard.length
  const view = await open(
    { 'tm-0': ['tm', '--encoding ternary'], 'rxm-0': ['rxm', '-O2'], 'pane-7': ['rxm', '--no-such-flag'] },
    { tree: TWO_RXM },
  )
  await until(() => steps('rxm-0', 'pane-7').join() === [O2, O0].join(), 'the refused view at its default')
  const mounts = mounted().length
  splitVia('tm-0', 'row', 'rxm')
  await until(() => mounted().length > mounts, 'another view')
  pickBinding('rxm-0', 'tm')
  pickBinding('lambda-0', 'llvm')
  await until(() => leafKind('lambda-0') === 'llvm', 'the switches')
  retype(view, 'let x = 2; x + 3')
  await until(() => stateIdle() && rxmSegments().some((s) => / 5 · /.test(s)), 'the edit')
  const heard = ear.heard.slice(from)
  const wants: LegWant[] = [
    ...requestsOf(heard, 'compile').flatMap(({ legs }) => legs),
    ...requestsOf(heard, 'ensure-leg').map(({ want }) => want),
  ]
  expect(
    wants.some(({ flags }) => flags === '-O2'),
    'precondition: the lines are heard',
  ).toBe(true)
  expect(wants.filter(({ view, flags }) => !parseLine(view, flags).ok)).toEqual([])
})
