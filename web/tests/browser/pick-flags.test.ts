import { beforeEach, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { splitLeaf } from '../../src/layout'
import type { FlagKind } from '../../src/view-flags'
import { pickExample } from './examples-fixture'
import {
  fourViews,
  lineOf,
  noticeText,
  pressToggle,
  segments,
  sourceBeside,
  stepTextOf,
  tmLeaves,
  undoButton,
  until,
} from './harness'
import {
  ARM64,
  flagsInput,
  type Lines,
  ONE_TM,
  OPTIMIZED,
  open,
  pressUndo,
  SPEED,
  typeFlags,
} from './own-flags-fixture'

/**
 * **AN EXAMPLE PICKED LEAVES EACH VIEW ITS FLAGS BUT A WIDTH, AND ITS `undo` PUTS BACK WHAT IT REPLACED AND NO MORE.**
 * A view that hiding another built since has a line that the pick did not change. **A VIEW SPLIT OFF OR SWITCHED SINCE
 * IS NOT HERE**: either gesture says so over the pick's notice, and its `undo` goes. `workspace.test.ts` has them, for
 * `undoneFlags`. A link's `undo` is `link-undo-flags.test.ts`'s.
 */

const PINNED = '--encoding unary --field-width 64'
const UNARY = '--encoding unary'

beforeEach(async () => {
  await page.viewport(1600, 1200)
})

it('an example picked takes the width out of each view’s flags alone, and its undo puts it back', async () => {
  // THE LINE pane-9 HAD AS A TM VIEW is kept for it, an rxm view now. pane-8 is on the page in another arrangement
  // alone.
  const before: Lines = {
    'tm-0': ['tm', PINNED],
    'pane-7': ['tm', '--encoding binary --field-width 32 -O1'],
    'pane-8': ['tm', '--encoding binary --field-width 48'],
    'pane-9': ['tm', '--encoding binary --field-width 16'],
    'rxm-0': ['rxm', '-O2'],
    'clif-0': ['clif', SPEED],
    'asm-0': ['asm', `${SPEED} ${ARM64}`],
    'llvm-0': ['llvm', '-O1'],
  }
  const views: readonly [string, FlagKind][] = [
    ['pane-7', 'tm'],
    ['pane-9', 'rxm'],
    ['clif-0', 'clif'],
    ['asm-0', 'asm'],
    ['llvm-0', 'llvm'],
  ]
  await open(before, {
    tree: views.reduce((tree, [leaf, kind]) => splitLeaf(tree, 'tm-0', 'row', leaf, kind), fourViews()),
    arrangements: { 'source+tm': sourceBeside('pane-8', 'tm') },
  })
  const lines = () => Object.keys(before).map(lineOf)
  const boxes = () => ['tm-0', 'pane-7', 'clif-0', 'asm-0'].map((leaf) => flagsInput(leaf).value)
  const [linesBefore, boxesBefore] = [lines(), boxes()]
  expect(linesBefore, 'precondition').toEqual(Object.values(before).map(([, line]) => line))

  await pickExample('fact')
  expect(lines()).toEqual([
    UNARY,
    '--encoding binary -O1',
    '--encoding binary',
    '--encoding binary',
    '-O2',
    SPEED,
    `${SPEED} ${ARM64}`,
    '-O1',
  ])
  expect(boxes()).toEqual([UNARY, '--encoding binary -O1', SPEED, `${SPEED} ${ARM64}`])
  await pressUndo()
  expect(lines()).toEqual(linesBefore)
  expect(boxes()).toEqual(boxesBefore)
  await until(() => segments().some((s) => s.startsWith('rxm (-O2) 15 ')), 'the program’s results')
  await until(() => stepTextOf('clif-0') === OPTIMIZED, 'the clif view’s run at its flags')
})

it('an undo leaves the TM view that hiding a view built since the pick at its own flags', async () => {
  await open({ 'pane-7': ['tm', PINNED] }, { tree: ONE_TM })
  await pickExample('fact')
  await pressToggle('rxm')
  await until(() => tmLeaves().join() === 'tm-0', 'the default views without rxm')
  expect(lineOf('tm-0'), 'precondition: that of the view hidden').toBe(UNARY)
  await pressUndo()
  expect([lineOf('pane-7'), lineOf('tm-0'), flagsInput('tm-0').value]).toEqual([PINNED, UNARY, UNARY])
})

it('an undo puts back the width of a view hidden since the pick', async () => {
  await open({ 'tm-0': ['tm', PINNED] })
  await pickExample('fact')
  await pressToggle('tm')
  await until(() => tmLeaves().length === 0, 'the TM view hidden')
  await pressUndo()
  await pressToggle('tm')
  await until(() => tmLeaves().join() === 'tm-0', 'the TM view back')
  expect([lineOf('tm-0'), flagsInput('tm-0').value]).toEqual([PINNED, PINNED])
})

it('flags typed in a view’s box end the undo of a pick, which would take away the program they are for', async () => {
  await open({ 'rxm-0': ['rxm', '-O2'] })
  await pickExample('fact')
  expect(undoButton(), 'precondition').not.toBeNull()
  await typeFlags('rxm-0', '-O1')
  await userEvent.keyboard('{Enter}')
  expect(lineOf('rxm-0')).toBe('-O1')
  expect([undoButton(), noticeText()]).toEqual([null, ''])
})
