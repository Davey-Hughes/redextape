import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { acceptsLine } from '../../src/view-flags'
import { parseWorkspace } from '../../src/workspace'
import { hearSessionWorkers } from './clif-fixture'
import { host, mountAt, panelToggle, until } from './harness'
import { LLVM_MATCH, llvmFetched, SOURCE_AND_LLVM, storeWorkspace } from './llvm-fixture'

/**
 * **A WORKSPACE STORED WHEN AN LLVM VIEW HAD ITS LISTING ALONE STILL OPENS**, the listing as it was left and the panels
 * it says nothing of open. **A FILE ALONE**, for `llvm-fetch.test.ts`'s reason: the fetch is the page's first.
 */

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  storeWorkspace(SOURCE_AND_LLVM, { panels: { 'llvm-0': { listing: false } } })
  ear = hearSessionWorkers()
  await commands.watchRequests('start', LLVM_MATCH)
  await mountAt(1280, 896)
}, 30_000)

afterAll(() => ear.restore())

const view = () => host('llvm-0') as HTMLElement
const open = () =>
  ['listing', 'values', 'stack', 'heap'].map((n) => panelToggle(view(), n).getAttribute('aria-expanded') === 'true')
const stored = () => parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY), acceptsLine)

describe('an llvm view stored with its listing alone', () => {
  it('opens with the listing closed as it was left, and draws its values', async () => {
    expect(await llvmFetched()).not.toEqual([])
    expect(open()).toEqual([false, true, true, true])
    await until(() => view().querySelector('.value-lines') !== null, 'the llvm view to draw a frame')
    expect(stored()?.tree, 'the tree it was stored with').toEqual(SOURCE_AND_LLVM)
  })

  it('stores a panel closed after that beside the listing', async () => {
    await userEvent.click(panelToggle(view(), 'heap'))
    expect(open()).toEqual([false, true, true, false])
    await until(() => stored()?.panels['llvm-0']?.heap === false, 'the heap stored closed')
    expect(stored()?.panels['llvm-0']).toEqual({ listing: false, heap: false })
  })
})
