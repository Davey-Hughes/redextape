import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { acceptsLine } from '../../src/view-flags'
import { parseWorkspace } from '../../src/workspace'
import { hearSessionWorkers } from './clif-fixture'
import { host, mountAt, mounted, until } from './harness'
import { LLVM_MATCH, llvmFetched, SOURCE_AND_LLVM, storeWorkspace } from './llvm-fixture'

/**
 * A stored workspace keeps an llvm view (LLVM IR view design §4, *Workspaces and links*): the page opens on it, lists
 * its module, and stores it back as it was. **A FILE ALONE**, for `llvm-fetch.test.ts`'s reason: the fetch is the
 * page's first.
 */

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  storeWorkspace(SOURCE_AND_LLVM)
  ear = hearSessionWorkers()
  await commands.watchRequests('start', LLVM_MATCH)
  await mountAt(1280, 896)
}, 30_000)

afterAll(() => ear.restore())

it('opens the stored llvm view, lists its module, and keeps it stored', async () => {
  expect(mounted()).toEqual(['source', 'llvm-0'])
  expect(host('llvm-0')?.dataset.kind).toBe('llvm')
  expect(await llvmFetched()).not.toEqual([])
  await until(() => host('llvm-0')?.querySelector('.clif-row') !== null, 'the llvm view to list the module')
  expect(parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY), acceptsLine)?.tree).toEqual(SOURCE_AND_LLVM)
})
