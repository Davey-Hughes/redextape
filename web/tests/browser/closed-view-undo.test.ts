import { beforeEach, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { splitLeaf } from '../../src/layout'
import { serializeWorkspace } from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import { pickExample } from './examples-fixture'
import {
  chooseEncoding,
  fourViews,
  fourViewWorkspace,
  lineOf,
  noticeText,
  pressToggle,
  sourceBeside,
  tmLeaves,
  until,
} from './harness'
import { closeTm, type Lines, NO_RXM, open, pressUndo } from './own-flags-fixture'

/**
 * **AN `undo` LEAVES A CLOSED VIEW ON ITS PEER'S LINE.** A TM view closed by its `✕`, which a hidden arrangement still
 * holds, follows the TM view still there, so that hiding another view, which brings it back, brings back no result of
 * an earlier choice. An example's `undo` puts back the lines of the views, a link's the whole workspace.
 *
 * **THE LINK'S CASE IS THE FIRST MOUNT**, as `mount` asks: an app mounted earlier would take the link too.
 */

const UNARY = '--encoding unary --field-width 64'
const BINARY = '--encoding binary --field-width 64'
const LINES: Lines = { 'tm-0': ['tm', UNARY], 'pane-7': ['tm', BINARY] }

beforeEach(async () => {
  await page.viewport(1600, 1200)
})

it('a closed view follows its peer still once a link that opened whole is undone', async () => {
  await open(LINES, {
    tree: splitLeaf(fourViews(), 'tm-0', 'column', 'pane-7', 'tm'),
    arrangements: { 'source+lambda+tm': NO_RXM },
  })
  await closeTm()
  expect(lineOf('tm-0'), 'precondition: it follows its peer').toBe(BINARY)
  location.hash = await linkBeforeFlags({
    program: 'let y = 10; y + 5',
    language: 'redextape',
    encoding: 'binary',
    workspace: serializeWorkspace(fourViewWorkspace()),
    positions: {},
  })
  await until(() => noticeText() === 'opened a shared link', 'the open')
  await pressUndo('put back the program and the workspace')
  expect([lineOf('tm-0'), lineOf('pane-7')]).toEqual([BINARY, BINARY])
  await chooseEncoding('unary', { leaf: 'pane-7' })
  expect(lineOf('pane-7'), 'precondition: the peer has changed').toBe(UNARY)
  await pressToggle('rxm')
  await until(() => tmLeaves().join() === 'tm-0', 'the arrangement without rxm')
  expect(lineOf('tm-0')).toBe(UNARY)
})

/**
 * A closed view follows the first view of its kind, which hiding another view can change while the `undo` is offered.
 * **CLOSED BEFORE THE PICK**: a view closed after it is said on the notice line, over the pick's `undo`.
 */
it('a closed view follows the peer now on the page once a pick is undone', async () => {
  const beside = (leaf: string) => splitLeaf(sourceBeside('rxm-0', 'rxm'), 'rxm-0', 'row', leaf, 'tm')
  const two = splitLeaf(
    splitLeaf(beside('tm-0'), 'rxm-0', 'row', 'lambda-0', 'lambda'),
    'tm-0',
    'column',
    'pane-7',
    'tm',
  )
  await open(
    { ...LINES, 'pane-8': ['tm', UNARY] },
    {
      tree: splitLeaf(two, 'pane-7', 'row', 'pane-8', 'tm'),
      arrangements: { 'source+rxm+tm': beside('pane-8'), 'source+tm': sourceBeside('tm-0', 'tm') },
    },
  )
  await closeTm()
  expect(lineOf('tm-0'), 'precondition: it follows the first of the two').toBe(BINARY)
  await pickExample('fact')
  await pressToggle('lambda')
  await until(() => tmLeaves().join() === 'pane-8', 'the arrangement without λ')
  await pressUndo('put back the program')
  expect(lineOf('pane-8'), 'precondition: the line it had').toBe(UNARY)
  await pressToggle('rxm')
  await until(() => tmLeaves().join() === 'tm-0', 'the arrangement without rxm')
  expect(lineOf('tm-0')).toBe(UNARY)
})
