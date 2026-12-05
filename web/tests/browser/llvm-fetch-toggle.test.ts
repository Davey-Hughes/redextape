import { beforeAll, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import { sleep } from './clif-fixture'
import { mountAt, pageCentreOf, toggle } from './harness'
import { LLVM_MATCH, llvmFetched, llvmRequests } from './llvm-fixture'

/**
 * A press on the llvm toggle fetches `pkg-llvm` as the button goes down, before the click that shows the view:
 * `llvm-fetch.test.ts`'s doc has why this is a file alone. **THE POINTER COMES STRAIGHT DOWN ON IT**, with no rest
 * first.
 */

beforeAll(async () => {
  await commands.watchRequests('start', LLVM_MATCH)
  await mountAt(1280, 896)
}, 30_000)

it('fetches as the toggle is pressed', async () => {
  expect(await llvmRequests(), 'precondition: nothing fetched before the press').toEqual([])
  const at = pageCentreOf(toggle('llvm'))
  await commands.mouse('move', at.x, at.y)
  await commands.mouse('down', at.x, at.y)
  try {
    expect(await llvmFetched()).not.toEqual([])
  } finally {
    await commands.mouse('up', at.x, at.y)
  }
  await sleep(100)
  expect(toggle('llvm').getAttribute('aria-pressed'), 'the release shows the view').toBe('true')
})
