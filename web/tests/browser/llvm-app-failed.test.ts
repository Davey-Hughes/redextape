import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { LLVM_COPY } from '../../src/llvm-view'
import { hearSessionWorkers } from './clif-fixture'
import { mountAt, mounted, until } from './harness'
import { LLVM_MATCH, llvmNotice, llvmView, rxmGoesOn, SOURCE_RXM_AND_LLVM, storeWorkspace } from './llvm-fixture'

/**
 * An llvm view whose package fails to load (LLVM IR view design §4, *With no rows*): it says so with a Retry named for
 * what it loads, the rxm view goes on, and Retry loads it, the view saying it loads while the package comes, then
 * listing the module.
 * **A FILE ALONE**, for `clif-app-failed.test.ts`'s reason: the session worker keeps a package it has loaded, so the
 * failure needs a page whose worker has loaded none, and the stored view is what makes the first request. It stays the
 * page's one program, since the leg of a program compiled after it asks for the package again.
 */

let ear: ReturnType<typeof hearSessionWorkers>

const notice = () => llvmView().querySelector<HTMLElement>('p.clif-notice')
const retry = () => llvmView().querySelector<HTMLButtonElement>('button.llvm-retry')
/** Whether `el` draws a box of its own. */
const drawn = (el: HTMLElement | null) => {
  const box = el?.getBoundingClientRect()
  return box !== undefined && box.width > 0 && box.height > 0
}

beforeAll(async () => {
  storeWorkspace(SOURCE_RXM_AND_LLVM)
  ear = hearSessionWorkers()
  await commands.failRequests(LLVM_MATCH, 1)
  await mountAt(1600, 896)
}, 30_000)

// THE HOLD AND THE ABORT ARE DROPPED IF NO REQUEST SPENT THEM, since either would keep back or abort the next
// `pkg-llvm` request any file in this tab makes.
afterAll(async () => {
  ear.restore()
  await commands.releaseRequests()
  await commands.failRequests(LLVM_MATCH, 0)
})

it('says the load failed, and on Retry says it is loading, then lists the module', async () => {
  expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'rxm-0', 'llvm-0'])
  await until(() => llvmNotice() === LLVM_COPY.failed, 'the llvm view to say the load failed')
  expect(drawn(notice())).toBe(true)
  expect(retry()?.textContent).toBe(LLVM_COPY.retry)
  expect(retry()?.getAttribute('aria-label')).toBe(LLVM_COPY.retryName)
  expect(retry()?.title).toBe(LLVM_COPY.retryName)
  expect(drawn(retry())).toBe(true)
  expect(llvmView().querySelector('.clif-row'), 'rows beside the failure').toBeNull()
  await rxmGoesOn()

  // HELD, so that the view's word for the load under way is certainly drawn, not raced.
  await commands.holdRequests(LLVM_MATCH)
  await userEvent.click(retry() as HTMLButtonElement)
  await until(() => llvmNotice() === LLVM_COPY.loading, 'the view to say it is loading')
  expect(retry(), 'Retry while loading').toBeNull()
  expect(document.activeElement, 'the focus handed to the listing’s toggle').toBe(
    llvmView().querySelector('.panel[data-panel="listing"] .panel-toggle'),
  )
  await commands.releaseRequests()
  await until(
    () => llvmView().querySelector('.clif-row') !== null,
    'Retry to load the package and the view to list rows',
  )
  expect(llvmNotice(), 'a notice beside the rows').toBeNull()
}, 30_000)
