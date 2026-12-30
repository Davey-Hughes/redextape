import type { EditorView } from '@codemirror/view'
import { beforeAll, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { SETTINGS_IN_FLAGS } from '../../src/program-store'
import { encodeLink } from '../../src/share-link'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import { live, mounted, noticeText, SHELL, stateIdle, stepTextOf, until } from './harness'
import { SOURCE_AND_LLVM } from './llvm-fixture'

/**
 * **AN LLVM POSITION CUT SHORT IS SAID, AND NO OTHER RUN'S IS WITH ONLY AN LLVM VIEW OPEN** (LLVM stepper design,
 * *Steps, caps and sharing*; Plan 7 part 6a spec §5.4). A clamp is said only of a run a view shows. The link is pasted
 * into the open page, a `hashchange`, and carries a light program whose runs end long before the link's steps, so the λ
 * and rxm positions clamp too, and neither is named.
 */

/** The program the page opens on, as `setup.ts` stores it, and its value. */
const OPENER = 'let x: Nat = 40; x + 2'

/** Whether the run of the program on the page is over with `value`: every leg but the llvm one has stopped by then. */
const runOver = (value: number): boolean =>
  stateIdle() && (document.querySelector('#results')?.textContent ?? '').includes(`λ ${value}`)

/** The notice of the llvm run alone stopped at its end, the step it shows caught. */
const LLVM_ENDED = /^the link's llvm step 100 is past the end of this run — showing step ([\d,]+)$/

let view: EditorView

beforeAll(async () => {
  await page.viewport(1280, 896)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(() => runOver(42) && view.state.doc.toString() === OPENER, 'the first compile')
})

it('says the llvm run’s clamp on a page of the source and llvm views, at the step the llvm view shows', async () => {
  location.hash = await encodeLink({
    ...SETTINGS_IN_FLAGS,
    program: OPENER,
    language: 'redextape',
    workspace: serializeWorkspace({ ...defaultWorkspace('wide'), tree: SOURCE_AND_LLVM, focused: 'source' }),
    positions: { lambda: 100, rxm: 100, llvm: 100 },
  })
  await until(() => LLVM_ENDED.test(noticeText()), 'the llvm run’s clamp')
  expect(mounted(), 'precondition: the page shows the source and llvm views').toEqual(['source', 'llvm-0'])
  expect(live()).toBe(noticeText())
  const shown = LLVM_ENDED.exec(noticeText())?.[1]
  expect(stepTextOf('llvm-0'), 'the llvm view is not on the step the notice names').toBe(`step ${shown} of ${shown}`)
})
