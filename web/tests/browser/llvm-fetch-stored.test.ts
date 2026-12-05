import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import { hearSessionWorkers, requestsOf } from './clif-fixture'
import { mountAt, mounted, until } from './harness'
import { LLVM_MATCH, llvmFetched, SOURCE_AND_LLVM, storeWorkspace } from './llvm-fixture'

/**
 * A stored workspace that shows an llvm view fetches `pkg-llvm` at start, as its view first draws, and asks for the
 * module once the run has compiled: `llvm-fetch.test.ts`'s doc has why this is a file alone.
 */

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  storeWorkspace(SOURCE_AND_LLVM)
  ear = hearSessionWorkers()
  await commands.watchRequests('start', LLVM_MATCH)
  await mountAt(1280, 896)
}, 30_000)

afterAll(() => ear.restore())

it('fetches at start for a stored workspace showing llvm, and asks for the module once', async () => {
  expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'llvm-0'])
  expect(await llvmFetched()).not.toEqual([])
  await until(() => requestsOf(ear.heard, 'llvm').length > 0, 'the page to ask for the module')
  expect(requestsOf(ear.heard, 'llvm-load').length, 'one load asked for').toBe(1)
  expect(requestsOf(ear.heard, 'llvm').map((r) => r.gen)).toEqual([1])
})
