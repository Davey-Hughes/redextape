import { beforeAll, expect, it } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { mountAt, mounted, toggle } from './harness'
import { LLVM_MATCH, llvmFetched, llvmRequests } from './llvm-fixture'

/** A pointer resting on the llvm toggle fetches `pkg-llvm`: `llvm-fetch.test.ts`'s doc has why this is a file alone. */

beforeAll(async () => {
  await commands.watchRequests('start', LLVM_MATCH)
  await mountAt(1280, 896)
}, 30_000)

it('fetches once the pointer rests on the llvm toggle', async () => {
  expect(mounted(), 'precondition: no llvm view').not.toContain('llvm-0')
  expect(await llvmRequests(), 'precondition: nothing fetched before the pointer came').toEqual([])
  await userEvent.hover(toggle('llvm'))
  expect(await llvmFetched()).not.toEqual([])
  expect(mounted(), 'a rest adds no view').not.toContain('llvm-0')
})
