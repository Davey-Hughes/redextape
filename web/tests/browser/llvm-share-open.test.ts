import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { SETTINGS_IN_FLAGS } from '../../src/program-store'
import { encodeLink } from '../../src/share-link'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import { hearSessionWorkers } from './clif-fixture'
import { host, mounted, noticeText, SHELL, stepTextOf, until } from './harness'
import { LLVM_MATCH, llvmFetched, SOURCE_AND_LLVM } from './llvm-fixture'

/**
 * A share link opened at start-up with an llvm view and its step (LLVM stepper design, *Steps, caps and sharing*): the
 * page opens on the view, fetches its package, lists the module and runs it to that step. **A FILE ALONE**: a link is
 * read at start-up, and the fetch is the page's first.
 */

const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''
/** The llvm step the link opens at, on the second line of `fact`'s first instruction. */
const AT = 42

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  const fragment = await encodeLink({
    ...SETTINGS_IN_FLAGS,
    program: FACT,
    language: 'redextape',
    workspace: serializeWorkspace({ ...defaultWorkspace('wide'), tree: SOURCE_AND_LLVM, focused: 'llvm-0' }),
    // THE PAGE'S OWN RXM RUN HAS A STEP IN EVERY LINK, view or no view.
    positions: { rxm: 0, llvm: AT },
  })
  history.replaceState(null, '', `${location.pathname}${location.search}${fragment}`)
  ear = hearSessionWorkers()
  await commands.watchRequests('start', LLVM_MATCH)
  document.body.innerHTML = SHELL
  await (await import('../../src/main')).ready
  await until(() => location.hash === '' && noticeText() === 'opened a shared link', 'the open')
}, 30_000)

afterAll(() => ear.restore())

it('opens the link’s llvm view at its step, and lists its module', async () => {
  expect(mounted()).toEqual(['source', 'llvm-0'])
  expect(await llvmFetched()).not.toEqual([])
  await until(() => stepTextOf('llvm-0') === `step ${AT} of 388`, 'the view at the link’s step')
  await until(
    () =>
      host('llvm-0')?.querySelector('.clif-row.is-next .clif-cell')?.textContent?.trim().startsWith('store ') === true,
    'the line that step runs next, in view',
  )
  expect(noticeText(), 'nothing said to be cut short').toBe('opened a shared link')
})
