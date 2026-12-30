import type { EditorView } from '@codemirror/view'
import { beforeAll, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { FIRST_LOAD } from '../../src/examples'
import { type LinkBeforeLlvmRun, linkBeforeLlvmRun } from '../links-before-llvm-run'
import { compile, frames, mounted, noticeText, SHELL, stateIdle, stepTextOf, until } from './harness'
import { LLVM_O2, linkMade } from './own-flags-fixture'

/**
 * **A LINK FROM BEFORE AN LLVM VIEW HAD A RUN OF ITS OWN OPENS THAT VIEW AT THE START** (LLVM stepper design, *Steps,
 * caps and sharing*), and each rxm view at the step the link has for its run, whichever view the link had it under.
 * Each link is pasted into the open page.
 *
 * **THE RXM STEP OF A LINK MADE AFTERWARDS SAYS WHICH RUN TOOK THE OLD LINK'S**: with no rxm view, the page's own rxm
 * run is at the default flags, and a step at the llvm view's flags is not one of its.
 */

let view: EditorView

beforeAll(async () => {
  await page.viewport(1600, 896)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
}, 30_000)

const RXM_O0 = 'step 30 of 84'
const RXM_O2 = 'step 20 of 57'

it.each<[LinkBeforeLlvmRun, Record<string, string>, rxm: number]>([
  ['llvm at -O2', { 'llvm-0': LLVM_O2 }, 0],
  ['llvm at -O2, rxm', { 'llvm-0': LLVM_O2, 'rxm-0': RXM_O0 }, 30],
  ['rxm, llvm at -O2', { 'rxm-0': RXM_O0, 'llvm-0': LLVM_O2 }, 30],
  ['llvm at -O2, rxm, rxm at -O2', { 'llvm-0': LLVM_O2, 'rxm-0': RXM_O0, 'rxm-1': RXM_O2 }, 30],
])(
  'of %s',
  async (views, want, rxm) => {
    await compile(view, '1')
    location.hash = await linkBeforeLlvmRun(views)
    await until(() => view.state.doc.toString() === FIRST_LOAD.text, 'the open')
    expect(mounted()).toEqual(['source', ...Object.keys(want)])
    const shown = () => Object.fromEntries(Object.keys(want).map((leaf) => [leaf, stepTextOf(leaf)]))
    await until(() => stateIdle() && JSON.stringify(shown()) === JSON.stringify(want), 'each view at its step')
    await frames()
    expect(shown(), 'and there to stay').toEqual(want)
    expect(noticeText()).toBe('opened a shared link')
    expect((await linkMade()).positions).toMatchObject({ rxm, llvm: 0 })
  },
  30_000,
)

/** The page takes no step from a run while it awaits the next, the llvm run's neither. */
it('is told from one shared before the llvm run has a step', async () => {
  expect(mounted(), 'precondition: an llvm view on the page').toContain('llvm-0')
  view.dispatch({ changes: { from: view.state.doc.length, insert: '\n' } })
  const link = await linkMade()
  expect(link.positions).toEqual({ llvm: 0 })
  expect(link).not.toHaveProperty('llvmOnRxm')
})
