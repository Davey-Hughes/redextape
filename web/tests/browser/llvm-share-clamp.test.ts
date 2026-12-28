import type { EditorView } from '@codemirror/view'
import { beforeAll, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import { live, mounted, noticeText, SHELL, stateIdle, stepTextOf, until } from './harness'
import { SOURCE_AND_LLVM } from './llvm-fixture'

/**
 * **AN LLVM VIEW SHOWS THE RXM RUN, SO AN RXM POSITION CUT SHORT IS SAID WITH ONLY AN LLVM VIEW OPEN** (LLVM IR view
 * design §4, *Workspaces and links*; Plan 7 part 6a spec §5.4). A clamp is said only of a leg a view shows, and the
 * llvm view draws the rxm leg's frames, so its step is the rxm step the notice names. The link is pasted into the open
 * page, a `hashchange`, and carries a light program under `unary`, whose run ends long before the link's steps, so
 * the λ and rxm positions both clamp; the λ leg, which no view shows, is not named.
 */

/** The program the page opens on, as `setup.ts` stores it, and its value. */
const OPENER = 'let x: Nat = 40; x + 2'

/** Whether the run of the program on the page is over with `value`: every leg has stopped by then. */
const runOver = (value: number): boolean =>
  stateIdle() && (document.querySelector('#results')?.textContent ?? '').includes(`λ ${value}`)

/** The notice of the rxm leg alone stopped at the end of its run, the step it shows caught. */
const RXM_ENDED = /^the link's rxm step 100 is past the end of this run — showing step ([\d,]+)$/

let view: EditorView

beforeAll(async () => {
  await page.viewport(1280, 896)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(() => runOver(42) && view.state.doc.toString() === OPENER, 'the first compile')
})

it('says the rxm leg’s clamp on a page of the source and llvm views, at the step the llvm view shows', async () => {
  location.hash = await linkBeforeFlags({
    program: OPENER,
    language: 'redextape',
    encoding: 'unary',
    workspace: serializeWorkspace({ ...defaultWorkspace('wide'), tree: SOURCE_AND_LLVM, focused: 'source' }),
    positions: { lambda: 100, rxm: 100 },
  })
  await until(() => RXM_ENDED.test(noticeText()), 'the rxm leg’s clamp')
  expect(mounted(), 'precondition: the page shows the source and llvm views').toEqual(['source', 'llvm-0'])
  expect(live()).toBe(noticeText())
  const shown = RXM_ENDED.exec(noticeText())?.[1]
  expect(stepTextOf('llvm-0'), 'the llvm view is not on the step the notice names').toBe(`step ${shown} of ${shown}`)
})
