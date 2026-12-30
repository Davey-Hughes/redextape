import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import { hearSessionWorkers, requestsOf } from './clif-fixture'
import { mountAt, mounted } from './harness'
import { LLVM_MATCH, llvmFetched, SOURCE_AND_LLVM, storeWorkspace } from './llvm-fixture'

/**
 * A stored workspace that shows an llvm view fetches `pkg-llvm` at start, through the first run, which carries the leg:
 * `llvm-fetch.test.ts`'s doc has why this is a file alone.
 */

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  storeWorkspace(SOURCE_AND_LLVM)
  ear = hearSessionWorkers()
  await commands.watchRequests('start', LLVM_MATCH)
  await mountAt(1280, 896)
}, 30_000)

afterAll(() => ear.restore())

it('fetches at start for a stored workspace showing llvm', async () => {
  expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'llvm-0'])
  const [first] = requestsOf(ear.heard, 'compile')
  expect(
    first?.legs.filter((want) => want.view === 'llvm'),
    'the leg the first run carries',
  ).toHaveLength(1)
  expect(
    requestsOf(ear.heard, 'llvm-load'),
    "precondition: the page asked for no llvm load, so a fetch is the run's",
  ).toEqual([])
  expect(await llvmFetched()).not.toEqual([])
})
