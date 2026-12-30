import { afterAll, beforeEach, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { type LayoutNode, splitLeaf } from '../../src/layout'
import { hearSessionWorkers, requestsOf } from './clif-fixture'
import {
  chooseEncoding,
  fourViews,
  frames,
  host,
  lineOf,
  mounted,
  pickBinding,
  pressToggle,
  sourceBeside,
  splitVia,
  stepTextOf,
  tmLeaves,
  until,
} from './harness'
import {
  AS_BUILT,
  closeTm,
  closeView,
  flagsInput,
  forward,
  type Lines,
  LLVM_O0,
  linkMade,
  NO_RXM,
  NO_TM,
  ONE_TM,
  OPTIMIZED,
  open,
  rxmSegments,
  SPEED,
  steps,
  tmAsked,
  tmSegments,
  typeFlags,
  UNARY,
  UNARY_RUN,
} from './own-flags-fixture'

/**
 * **THE PAGE HAS AN RXM AND A TM RUN WHETHER OR NOT A VIEW SHOWS ONE**, for the results line: the run of a view on
 * screen, or with none there that of the view hidden last. A view hidden or closed is to change no result unasked.
 */

const ear = hearSessionWorkers()
afterAll(() => ear.restore())
beforeEach(async () => {
  await page.viewport(1600, 1200)
})

describe('the page’s own run of a kind', () => {
  const UNARY_TM: Lines = { 'tm-0': ['tm', UNARY] }

  it('is that of the view hidden last, whichever others are hidden', async () => {
    const older = splitLeaf(sourceBeside('rxm-0', 'rxm'), 'rxm-0', 'row', 'pane-9', 'tm')
    await open({ ...UNARY_TM, 'pane-9': ['tm', '--encoding binary'] }, { arrangements: { 'source+rxm+tm': older } })
    await until(() => tmSegments().some((s) => UNARY_RUN.test(s)), 'precondition: the unary run')
    const from = ear.heard.length
    await pressToggle('tm')
    await until(() => !mounted().includes('tm-0'), 'the TM view hidden')
    expect(tmAsked(ear, from)).toEqual([])
    expect(tmSegments()).toEqual([expect.stringMatching(UNARY_RUN)])
  })

  /** An llvm view's flags are its own run's: it lowers a program for itself, and shows no rxm run. */
  it('is that of the rxm view hidden, and not of an llvm view on screen', async () => {
    const from = ear.heard.length
    await open(
      { 'rxm-0': ['rxm', '-O2'] },
      {
        tree: sourceBeside('llvm-0', 'llvm'),
        focused: 'llvm-0',
        arrangements: { 'source+rxm': sourceBeside('rxm-0', 'rxm') },
      },
    )
    await until(() => stepTextOf('llvm-0') === LLVM_O0, 'the llvm view’s run, at the default')
    expect(rxmSegments()).toEqual([expect.stringMatching(/ 15 · 57 /)])
    const asked = requestsOf(ear.heard.slice(from), 'compile').flatMap(({ legs }) => legs)
    const flagsOf = (view: 'rxm' | 'llvm') => asked.flatMap((want) => (want.view === view ? [want.flags] : []))
    expect([new Set(flagsOf('rxm')), new Set(flagsOf('llvm'))]).toEqual([new Set(['-O2']), new Set([''])])
  })

  /** A reader gets the default's run, whose result may be another. */
  it('is in a link with neither its line nor its step once its view is hidden', async () => {
    await open({ 'tm-0': ['tm', '--encoding unary'] })
    await until(() => stepTextOf('tm-0').startsWith('step 0 of '), 'precondition: the unary run')
    forward('tm-0')
    const linked = async () => {
      const { workspace, positions, steps } = await linkMade()
      return [Object.values(workspace.flags ?? {}).filter(({ kind }) => kind === 'tm'), positions.tm, steps]
    }
    expect(await linked(), 'precondition').toEqual([[{ kind: 'tm', line: '--encoding unary' }], 1, undefined])
    await pressToggle('tm')
    await until(() => !mounted().includes('tm-0'), 'the TM view hidden')
    expect(await linked()).toEqual([[], undefined, undefined])
  })

  it('stays as it was where hiding another view builds the default views', async () => {
    await open({ 'pane-7': ['tm', UNARY] }, { tree: ONE_TM })
    await until(() => tmSegments().some((s) => UNARY_RUN.test(s)), 'precondition: the unary run')
    const from = ear.heard.length
    await pressToggle('rxm')
    await until(() => tmLeaves()[0] === 'tm-0', 'the default views without rxm')
    expect(tmAsked(ear, from)).toEqual([])
    expect(tmSegments()).toEqual([expect.stringMatching(UNARY_RUN)])
    expect(lineOf('tm-0')).toBe(UNARY)
  })

  /** Two TM views at unary, of which `hidden` alone knows the second where `tree` does not have it. */
  async function openTwo(tree: LayoutNode, hidden: LayoutNode): Promise<number> {
    await open({ ...UNARY_TM, 'pane-7': ['tm', UNARY] }, { tree, arrangements: { 'source+lambda+tm': hidden } })
    await until(() => tmSegments().some((s) => UNARY_RUN.test(s)), 'precondition: the unary run')
    return ear.heard.length
  }

  it('stays as it was where hiding another view brings back a TM view closed since', async () => {
    const from = await openTwo(splitLeaf(fourViews(), 'tm-0', 'column', 'pane-7', 'tm'), NO_RXM)
    await closeTm()
    await pressToggle('rxm')
    await until(() => tmLeaves().join() === 'tm-0', 'the arrangement without rxm')
    expect(tmAsked(ear, from)).toEqual([])
    expect(tmSegments()).toEqual([expect.stringMatching(UNARY_RUN)])
    expect(lineOf('tm-0')).toBe(UNARY)
  })

  /** The closed view is one that hiding another brings back: at its old line it would bring back its old result. */
  it.each([
    ['its flags change', '--encoding binary --field-width 64', () => chooseEncoding('binary', { leaf: 'pane-7' })],
    [
      'it closes too',
      '--encoding binary',
      async () => host('pane-7')?.querySelector<HTMLElement>('.view-close')?.click(),
    ],
  ])('is, for a view closed since, that of the view still there as %s', async (_, line, change) => {
    const two = splitLeaf(fourViews(), 'tm-0', 'column', 'pane-7', 'tm')
    const tree = splitLeaf(two, 'pane-7', 'row', 'pane-8', 'tm')
    const lines: Lines = { ...UNARY_TM, 'pane-7': ['tm', UNARY], 'pane-8': ['tm', '--encoding binary'] }
    await open(lines, { tree, arrangements: { 'source+lambda+tm': NO_RXM } })
    await until(() => tmSegments().length === 2, 'precondition: two TM runs')
    await closeTm()
    await change()
    await until(() => !tmSegments().some((s) => /encoding unary/.test(s)), 'no unary run')
    await pressToggle('rxm')
    await until(() => tmLeaves().join() === 'tm-0', 'the arrangement without rxm')
    expect(lineOf('tm-0')).toBe(line)
  })

  /** The last of them on screen has no view left to follow but one closed before it, which follows it. */
  it('is, where every TM view is closed and a hidden arrangement holds them, that of the last one closed', async () => {
    const two = (tree: LayoutNode) => splitLeaf(tree, 'tm-0', 'column', 'pane-7', 'tm')
    const from = await openTwo(two(fourViews()), two(NO_RXM))
    await closeView('pane-7')
    await closeTm()
    expect(['tm-0', 'pane-7'].map(lineOf)).toEqual([UNARY, UNARY])
    expect([tmAsked(ear, from), tmSegments()]).toEqual([[], [expect.stringMatching(UNARY_RUN)]])
  })

  it('is, for a clif view closed since, that of the clif view still there as its flags change', async () => {
    const tree = splitLeaf(NO_TM, 'clif-0', 'column', 'pane-7', 'clif')
    await open({ 'clif-0': ['clif', SPEED] }, { tree, arrangements: { 'source+clif': sourceBeside('clif-0', 'clif') } })
    await until(() => steps('clif-0', 'pane-7').join() === [OPTIMIZED, AS_BUILT].join(), 'precondition: the two runs')
    await closeView('clif-0')
    await typeFlags('pane-7', '--cranelift-opt none')
    await userEvent.keyboard('{Enter}')
    await until(() => lineOf('pane-7') === '--cranelift-opt none', 'the line')
    await pressToggle('rxm')
    await until(() => mounted().includes('clif-0'), 'the arrangement without rxm')
    expect(lineOf('clif-0')).toBe('--cranelift-opt none')
  })

  /** No gesture reaches a view that has closed: what is held here is that a box left behind can do nothing. */
  it('takes no line from the box of a view closed since, though a hidden arrangement holds the view', async () => {
    await open(UNARY_TM, { arrangements: { 'source+lambda+tm': NO_RXM } })
    await until(() => tmSegments().some((s) => UNARY_RUN.test(s)), 'precondition: the unary run')
    const box = flagsInput('tm-0')
    await closeTm()
    const from = ear.heard.length
    box.value = '--encoding binary'
    box.dispatchEvent(new InputEvent('input'))
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }))
    await frames()
    expect([lineOf('tm-0'), tmAsked(ear, from)]).toEqual([undefined, []])
  })

  it('goes to the hidden TM view where the one on screen is closed, and no view built next takes that line', async () => {
    const from = await openTwo(fourViews(), splitLeaf(NO_RXM, 'tm-0', 'column', 'pane-7', 'tm'))
    await closeTm()
    expect(tmAsked(ear, from)).toEqual([])
    expect(tmSegments()).toEqual([expect.stringMatching(UNARY_RUN)])
    splitVia('rxm-0', 'row', 'tm')
    pickBinding('lambda-0', 'tm')
    await until(() => tmLeaves().length === 2, 'two TM views built')
    expect(tmLeaves()).not.toContain('tm-0')
    expect(tmLeaves().map(lineOf)).toEqual([undefined, undefined])
  })
})
