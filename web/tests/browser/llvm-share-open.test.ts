import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import { hearSessionWorkers } from './clif-fixture'
import { host, mounted, noticeText, SHELL, stepTextOf, until } from './harness'
import { LLVM_MATCH, llvmFetched, SOURCE_AND_LLVM } from './llvm-fixture'

/**
 * A share link opened at start-up with an llvm view (LLVM IR view design §4, *Workspaces and links*): the page opens on
 * the view, fetches its package and lists the module, at the link's rxm position, the view's step, since it holds no
 * position of its own. **A FILE ALONE**: a link is read at start-up, and the fetch is the page's first.
 */

const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''
/** The rxm step the link opens at. */
const AT = 4

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  const fragment = await linkBeforeFlags({
    program: FACT,
    language: 'redextape',
    encoding: 'unary',
    workspace: serializeWorkspace({ ...defaultWorkspace('wide'), tree: SOURCE_AND_LLVM, focused: 'llvm-0' }),
    positions: { rxm: AT },
  })
  history.replaceState(null, '', `${location.pathname}${location.search}${fragment}`)
  ear = hearSessionWorkers()
  await commands.watchRequests('start', LLVM_MATCH)
  document.body.innerHTML = SHELL
  await (await import('../../src/main')).ready
  await until(() => location.hash === '' && noticeText() === 'opened a shared link', 'the open')
}, 30_000)

afterAll(() => ear.restore())

it('opens the link’s llvm view at the rxm position, and lists its module', async () => {
  expect(mounted()).toEqual(['source', 'llvm-0'])
  expect(await llvmFetched()).not.toEqual([])
  await until(() => host('llvm-0')?.querySelector('.clif-row') !== null, 'the llvm view to list the module')
  await until(() => stepTextOf('llvm-0').startsWith(`step ${AT} of`), 'the view at the link’s rxm position')
})
