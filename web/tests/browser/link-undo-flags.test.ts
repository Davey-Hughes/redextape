import { beforeAll, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { linkBeforeFlags } from '../link-before-flags'
import { lineOf, noticeText, pressToggle, tmLeaves, until } from './harness'
import { flagsInput, ONE_TM, open, pressUndo } from './own-flags-fixture'

/**
 * **THE `undo` OF A LINK THAT OPENED ITS PROGRAM ALONE PUTS BACK THE FLAGS THE LINK REPLACED AND NO MORE**, as that of
 * an example does (`pick-flags.test.ts`). ONE MOUNT FOR THE FILE: the page mounted first would go on hearing
 * `hashchange`.
 */

const PINNED = '--encoding unary --field-width 64'
const LINKED = '--encoding binary --field-width 16'

/** Paste a link from before views had flags whose workspace is refused, so that its settings go to the page's views. */
async function pasteAlone(program: string): Promise<void> {
  location.hash = await linkBeforeFlags({
    program,
    language: 'redextape',
    encoding: 'binary',
    width: 16,
    workspace: '{}',
    positions: {},
  })
  await until(() => noticeText().startsWith("opened a shared link's program"), 'the open')
  expect([lineOf('pane-7'), lineOf('rxm-0')], 'precondition: the link’s settings').toEqual([LINKED, ''])
}

beforeAll(async () => {
  await page.viewport(1600, 1200)
  await open({ 'pane-7': ['tm', PINNED], 'rxm-0': ['rxm', '-O2'] }, { tree: ONE_TM })
})

it('leaves a view that hiding another built since at its own flags', async () => {
  await pasteAlone('let y = 10; y + 5')
  await pressToggle('lambda')
  await until(() => tmLeaves().join() === 'tm-0', 'the default views without λ')
  expect(lineOf('tm-0'), 'precondition: that of the view hidden').toBe(LINKED)
  await pressUndo()
  expect([lineOf('pane-7'), lineOf('rxm-0'), lineOf('tm-0')]).toEqual([PINNED, '-O2', LINKED])
  await pressToggle('lambda')
  await until(() => tmLeaves().join() === 'pane-7', 'the four views')
  expect([flagsInput('pane-7').value, flagsInput('rxm-0').value]).toEqual([PINNED, '-O2'])
})
