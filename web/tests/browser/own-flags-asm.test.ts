import { afterAll, beforeEach, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { ASM_COPY } from '../../src/asm-view'
import { INTENT_MS } from '../../src/clif-intent'
import { type LayoutNode, splitLeaf } from '../../src/layout'
import { hearSessionWorkers, requestsOf, sleep, viewRequestsOf } from './clif-fixture'
import {
  chooseListing,
  chooseTarget,
  controlIn,
  frames,
  host,
  leafKind,
  lineOf,
  listingShown,
  moreOf,
  mounted,
  paneByLeaf,
  pickBinding,
  pressToggle,
  segments,
  sourceBeside,
  stateIdle,
  stepTextOf,
  targetChoice,
  targetShown,
  toggle,
  until,
  viewMenu,
} from './harness'
import {
  ARM64,
  AS_BUILT,
  AT_REST,
  asmSegments,
  closeView,
  flagsInput,
  hearMount,
  type Lines,
  noticeOf,
  OPTIMIZED,
  onArm64,
  open,
  rowCountOf,
  SPEED,
  steps,
  TWO_ASM,
  TWO_CLIF,
  typeFlags,
} from './own-flags-fixture'

/**
 * **EACH ASM VIEW RUNS ITS OWN LINE, AND SAYS THE LOAD OF ITS OWN TARGET'S PACKAGE**: `own-flags.test.ts`'s cases for
 * the asm views. Those of an arm64 view beside an x86-64 one are `own-flags-arm64.test.ts`'s.
 */

const ear = hearSessionWorkers()
afterAll(() => ear.restore())
beforeEach(async () => {
  await page.viewport(1600, 1200)
})

const retryOf = (leaf: string) => paneByLeaf(leaf).querySelector<HTMLButtonElement>('button.asm-retry')
/** The targets whose package the page has asked for since `from`. */
const loadsAsked = ({ heard }: Pick<typeof ear, 'heard'>, from: number) =>
  requestsOf(heard.slice(from), 'asm-load').map(({ target }) => target)
/** The asm runs it has asked for since `from`. */
const legsAsked = ({ heard }: Pick<typeof ear, 'heard'>, from: number) =>
  viewRequestsOf(heard.slice(from), 'asm').flatMap((r) => (r.kind === 'ensure-leg' ? [r.key] : []))

describe('two asm views at two lines', () => {
  it('show a listing as built and one optimized, which each step on their own', async () => {
    await open({ 'pane-7': ['asm', SPEED] }, { tree: TWO_ASM, focused: 'asm-0' })
    await until(() => steps('asm-0', 'pane-7').every((s) => AT_REST.test(s)), 'the two runs')
    await until(() => asmSegments().length === 2, 'a result of each')
    const [built, optimized] = steps('asm-0', 'pane-7')
    expect(optimized).not.toBe(built)
    controlIn(paneByLeaf('asm-0'), '▶')?.click()
    controlIn(paneByLeaf('asm-0'), '▶')?.click()
    expect(steps('asm-0', 'pane-7')).toEqual([built?.replace('step 0', 'step 2'), optimized])
    controlIn(paneByLeaf('pane-7'), '▶')?.click()
    expect(steps('asm-0', 'pane-7')).toEqual([
      built?.replace('step 0', 'step 2'),
      optimized?.replace('step 0', 'step 1'),
    ])
  })

  it('show x86-64, which steps, beside arm64, which does not', async () => {
    await open({ 'pane-7': ['asm', ARM64] }, { tree: TWO_ASM, focused: 'asm-0' })
    await until(() => AT_REST.test(stepTextOf('asm-0')) && onArm64('pane-7'), 'the two listings')
    expect([targetShown('asm-0'), targetShown('pane-7')]).toEqual(['x86-64', 'arm64'])
    expect([noticeOf('asm-0'), paneByLeaf('pane-7').querySelector('.view-steps')]).toEqual([null, null])
    expect(controlIn(paneByLeaf('asm-0'), '▶')?.disabled).toBe(false)
  })
})

describe('an asm view’s flags box and its ⋯', () => {
  it('change that view alone, its listing, its target and its run', async () => {
    await open({}, { tree: TWO_ASM, focused: 'asm-0' })
    await until(() => steps('asm-0', 'pane-7').every((s) => AT_REST.test(s)), 'precondition: both runs')
    const [built, rows] = [stepTextOf('asm-0'), rowCountOf('asm-0')]
    expect([stepTextOf('pane-7'), rowCountOf('pane-7')], 'precondition: one run').toEqual([built, rows])
    const from = ear.heard.length
    await chooseListing('optimized', { leaf: 'pane-7' })
    await until(() => AT_REST.test(stepTextOf('pane-7')) && stepTextOf('pane-7') !== built, 'the optimized run')
    expect([stepTextOf('asm-0'), rowCountOf('asm-0'), flagsInput('asm-0').value]).toEqual([built, rows, ''])
    expect([listingShown('asm-0'), listingShown('pane-7')]).toEqual(['as-built', 'optimized'])
    expect([lineOf('asm-0'), lineOf('pane-7'), flagsInput('pane-7').value]).toEqual([undefined, SPEED, SPEED])
    await typeFlags('asm-0', ARM64)
    await userEvent.keyboard('{Enter}')
    await until(() => onArm64('asm-0'), 'the arm64 listing')
    expect([targetShown('asm-0'), targetShown('pane-7')]).toEqual(['arm64', 'x86-64'])
    expect([noticeOf('pane-7'), listingShown('pane-7')]).toEqual([null, 'optimized'])
    expect(stepTextOf('pane-7')).toMatch(AT_REST)
    expect(requestsOf(ear.heard.slice(from), 'compile')).toEqual([])
  })

  it('leave the clif views as they are, whose own leave the asm views', async () => {
    const tree = splitLeaf(TWO_CLIF, 'clif-0', 'column', 'asm-0', 'asm')
    const lines: Lines = { 'pane-7': ['clif', SPEED] }
    await open(lines, { tree: splitLeaf(tree, 'pane-7', 'column', 'pane-8', 'asm'), focused: 'clif-0' })
    const all = ['clif-0', 'pane-7', 'asm-0', 'pane-8']
    await until(() => steps(...all).every((s) => AT_REST.test(s)), 'the four runs')
    const [built, optimized, asm] = steps(...all)
    expect([built, optimized, stepTextOf('pane-8')], 'precondition').toEqual([AS_BUILT, OPTIMIZED, asm])
    await chooseListing('optimized', { leaf: 'pane-8' })
    await until(() => stepTextOf('pane-8') !== asm && AT_REST.test(stepTextOf('pane-8')), 'the optimized asm run')
    expect(steps('clif-0', 'pane-7', 'asm-0')).toEqual([AS_BUILT, OPTIMIZED, asm])
    expect(all.map(lineOf)).toEqual([undefined, SPEED, undefined, SPEED])
    const now = steps('asm-0', 'pane-8')
    await chooseListing('as-built', { leaf: 'pane-7' })
    await until(() => stepTextOf('pane-7') === AS_BUILT, 'the clif view as built')
    expect(steps('asm-0', 'pane-8')).toEqual(now)
    expect(all.map(lineOf)).toEqual([undefined, '--cranelift-opt none', undefined, SPEED])
  })
})

describe('the load of an asm view’s target', () => {
  it('shows Retry in the arm64 view alone where arm64’s failed, which asks for arm64 again', async () => {
    const own = hearMount()
    await open({ 'pane-7': ['asm', ARM64] }, { tree: TWO_ASM, focused: 'asm-0' })
    await until(() => AT_REST.test(stepTextOf('asm-0')) && onArm64('pane-7'), 'the two listings')
    const [step, rows] = [stepTextOf('asm-0'), rowCountOf('asm-0')]
    own.inject({ kind: 'asm-load', target: 'arm64', state: 'failed', error: 'offline' })
    await until(() => retryOf('pane-7') !== null, 'the arm64 view to offer Retry')
    expect(noticeOf('pane-7')).toContain(`${ASM_COPY.failed} (offline)`)
    expect([retryOf('asm-0'), noticeOf('asm-0'), stepTextOf('asm-0'), rowCountOf('asm-0')]).toEqual([
      null,
      null,
      step,
      rows,
    ])

    const from = own.heard.length
    own.hold()
    await userEvent.click(retryOf('pane-7') as HTMLButtonElement)
    await frames()
    const asked = [loadsAsked(own, from), legsAsked(own, from)]
    expect([noticeOf('pane-7'), noticeOf('asm-0')], 'while it is on its way').toEqual([ASM_COPY.loading, null])
    await own.release()
    expect(asked, 'at the press, and its run alone').toEqual([['arm64'], ['asm:0:none:arm64']])
    await until(() => onArm64('pane-7'), 'the arm64 listing again')
    expect([loadsAsked(own, from), legsAsked(own, from)], 'and no more').toEqual(asked)
    expect([retryOf('pane-7'), stepTextOf('asm-0'), rowCountOf('asm-0')]).toEqual([null, step, rows])
  })

  it('is of the view’s own target as its ⋯ opens, and of the other as that choice is rested on', async () => {
    const own = hearMount()
    await open({ 'asm-0': ['asm', ARM64] }, { tree: sourceBeside('asm-0', 'asm'), focused: 'asm-0' })
    await until(() => onArm64('asm-0'), 'the arm64 listing')
    own.inject({ kind: 'asm-load', target: 'arm64', state: 'failed', error: 'offline' })
    await until(() => retryOf('asm-0') !== null, 'precondition: the load failed')
    const from = own.heard.length
    await userEvent.click(moreOf(paneByLeaf('asm-0')))
    await until(() => viewMenu(paneByLeaf('asm-0')).matches(':popover-open'), 'the menu')
    await until(() => onArm64('asm-0'), 'the arm64 listing again')
    expect(loadsAsked(own, from), 'never x86-64’s, which has Blink with it').toEqual(['arm64'])
    await userEvent.hover(targetChoice('x86-64'))
    await until(() => loadsAsked(own, from).length > 1, 'the load of the choice rested on')
    expect(loadsAsked(own, from)).toEqual(['arm64', 'x86-64'])
    expect(targetShown(), 'not picked').toBe('arm64')
    await userEvent.keyboard('{Escape}')
  })

  /** The asm toggle stands for the views its press shows, which the arrangement put away holds. */
  it('is of each view that the asm toggle would show, as that is rested on', async () => {
    const one = splitLeaf(sourceBeside('rxm-0', 'rxm'), 'rxm-0', 'row', 'asm-0', 'asm')
    const lines: Lines = { 'asm-0': ['asm', ARM64], 'pane-9': ['asm', SPEED] }
    /** The targets asked for as the toggle is rested on, `hidden` being what it would show. */
    const asked = async (hidden: LayoutNode) => {
      await open(lines, {
        tree: sourceBeside('rxm-0', 'rxm'),
        focused: 'rxm-0',
        arrangements: { 'source+rxm+asm': hidden, 'source+asm': sourceBeside('pane-9', 'asm') },
      })
      await until(stateIdle, 'the page at rest')
      const from = ear.heard.length
      await userEvent.unhover(toggle('asm'))
      await userEvent.hover(toggle('asm'))
      await until(() => loadsAsked(ear, from).length > 0, 'a load')
      await sleep(INTENT_MS)
      return loadsAsked(ear, from).toSorted()
    }
    expect(await asked(one), 'of no view that another arrangement holds').toEqual(['arm64'])
    expect(await asked(splitLeaf(one, 'asm-0', 'column', 'pane-9', 'asm')), 'of both').toEqual(['arm64', 'x86-64'])
  })
})

/** A view that changes its kind keeps the line it had for it, and takes none from its new peers. */
it('a TM view switched to asm beside an asm view starts at its own default, and is back at its line', async () => {
  const tree: LayoutNode = splitLeaf(sourceBeside('tm-0', 'tm'), 'tm-0', 'row', 'asm-0', 'asm')
  const UNARY = '--encoding unary --field-width 64'
  await open({ 'tm-0': ['tm', UNARY], 'asm-0': ['asm', ARM64] }, { tree, focused: 'tm-0' })
  const tm = () => segments().filter((s) => s.startsWith('TM'))
  const unary = [expect.stringMatching(/ · width 64 \(pinned\)$/)]
  await until(() => stateIdle() && onArm64('asm-0') && tm().length === 1, 'precondition: the two views')
  expect(tm()).toEqual(unary)
  pickBinding('tm-0', 'asm')
  await until(() => leafKind('tm-0') === 'asm' && AT_REST.test(stepTextOf('tm-0')), 'the TM view as an asm view')
  expect([flagsInput('tm-0').value, targetShown('tm-0')]).toEqual(['', 'x86-64'])
  expect([lineOf('asm-0'), onArm64('asm-0')]).toEqual([ARM64, true])
  pickBinding('tm-0', 'tm')
  await until(() => stateIdle() && / · width 64 \(pinned\)$/.test(tm().join()), 'the TM run it had')
  expect(tm()).toEqual(unary)
  expect([lineOf('tm-0'), flagsInput('tm-0').value]).toEqual([UNARY, UNARY])
  expect(leafKind('tm-0')).toBe('tm')
  expect(lineOf('asm-0')).toBe(ARM64)
})

it('an asm view closed that a hidden arrangement holds follows the asm view still there', async () => {
  const beside = splitLeaf(sourceBeside('rxm-0', 'rxm'), 'rxm-0', 'row', 'asm-0', 'asm')
  await open(
    { 'asm-0': ['asm', SPEED] },
    {
      tree: splitLeaf(beside, 'asm-0', 'column', 'pane-7', 'asm'),
      arrangements: { 'source+asm': sourceBeside('asm-0', 'asm') },
    },
  )
  await until(() => steps('asm-0', 'pane-7').every((s) => AT_REST.test(s)), 'precondition: the two runs')
  await closeView('asm-0')
  await chooseTarget('arm64', { leaf: 'pane-7' })
  expect(lineOf('pane-7')).toBe(ARM64)
  await pressToggle('rxm')
  await until(() => mounted().includes('asm-0'), 'the arrangement without rxm')
  expect([lineOf('asm-0'), host('pane-7')]).toEqual([ARM64, null])
  await until(() => onArm64('asm-0'), 'its listing')
})
