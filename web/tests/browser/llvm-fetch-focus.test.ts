import { beforeAll, expect, it } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { mountAt, toggle } from './harness'
import { LLVM_MATCH, llvmFetched, llvmRequests } from './llvm-fixture'

/**
 * The llvm toggle taking the focus fetches `pkg-llvm` at once: `llvm-fetch.test.ts`'s doc has why this is a file alone.
 * **THE TABS START ON THE λ TOGGLE**, before llvm's in the header, so that the focus reaches it by Tab.
 */

/** The most presses of Tab the walk from the λ toggle may take. */
const MOST_TABS = 8

beforeAll(async () => {
  await commands.watchRequests('start', LLVM_MATCH)
  await mountAt(1280, 896)
}, 30_000)

it('fetches when the toggle takes focus', async () => {
  expect(await llvmRequests(), 'precondition: nothing fetched before the focus came').toEqual([])
  toggle('lambda').focus()
  for (let tabs = 0; tabs < MOST_TABS && document.activeElement !== toggle('llvm'); tabs += 1) await userEvent.tab()
  expect(document.activeElement, 'precondition: Tab reached the llvm toggle').toBe(toggle('llvm'))
  expect(await llvmFetched()).not.toEqual([])
})
