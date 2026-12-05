import { beforeAll, expect, it } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { mountAt, toggle } from './harness'
import { LLVM_MATCH, llvmFetched, llvmRequests } from './llvm-fixture'

/**
 * A pointer resting on the llvm toggle in the workspace menu, where a narrow window puts the toggles, fetches
 * `pkg-llvm`, as it does in the header: the same button carries the same listener wherever it is.
 * `llvm-fetch.test.ts`'s doc has why this is a file alone.
 */

beforeAll(async () => {
  await commands.watchRequests('start', LLVM_MATCH)
  await mountAt(600, 896)
}, 30_000)

it('fetches once the pointer rests on the llvm toggle in the workspace menu', async () => {
  expect(await llvmRequests(), 'precondition: nothing fetched before the pointer came').toEqual([])
  const menu = document.querySelector('#workspace-menu') as HTMLElement
  await userEvent.click(document.querySelector('#workspace') as HTMLElement)
  expect(menu.matches(':popover-open'), 'precondition: the workspace menu is open').toBe(true)
  expect(menu.contains(toggle('llvm')), 'precondition: the llvm toggle is in the workspace menu').toBe(true)
  expect(await llvmRequests(), 'precondition: opening the menu fetched nothing').toEqual([])
  await userEvent.hover(toggle('llvm'))
  expect(await llvmFetched()).not.toEqual([])
})
