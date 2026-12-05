import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { LLVM_COPY } from '../../src/llvm-view'
import { hearSessionWorkers } from './clif-fixture'
import { compile, host, mountAt, mounted, until } from './harness'
import { SOURCE_AND_LLVM, storeWorkspace } from './llvm-fixture'

/**
 * An llvm view whose package fails to load (LLVM IR view design §4, *With no rows*): it says so with a Retry named for
 * what it loads, and Retry loads it, the view saying it loads while the package comes, then listing the module.
 * **A FILE ALONE**, for `clif-app-failed.test.ts`'s reason: the session worker keeps a package it has loaded, so the
 * failure needs a page whose worker has loaded none, and the stored view is what makes the first request.
 */

/** `pkg-llvm`'s module and its wasm, the module asked for first. */
const MATCH = 'pkg-llvm/redextape_llvm_wasm'
const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''

let ear: ReturnType<typeof hearSessionWorkers>

const llvm = () => host('llvm-0') as HTMLElement
const notice = () => llvm().querySelector<HTMLElement>('p.clif-notice')
/** The notice's sentence, without the label of the button after it. */
const sentence = () => notice()?.firstChild?.textContent ?? ''
const retry = () => llvm().querySelector<HTMLButtonElement>('button.llvm-retry')
/** Whether `el` draws a box of its own. */
const drawn = (el: HTMLElement | null) => {
  const box = el?.getBoundingClientRect()
  return box !== undefined && box.width > 0 && box.height > 0
}

beforeAll(async () => {
  storeWorkspace(SOURCE_AND_LLVM)
  ear = hearSessionWorkers()
  await commands.failRequests(MATCH, 1)
  await mountAt(1280, 896)
}, 30_000)

// THE HOLD AND THE ABORT ARE DROPPED IF NO REQUEST SPENT THEM, since either would keep back or abort the next
// `pkg-llvm` request any file in this tab makes.
afterAll(async () => {
  ear.restore()
  await commands.releaseRequests()
  await commands.failRequests(MATCH, 0)
})

it('says the load failed, and on Retry says it is loading, then lists the module', async () => {
  expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'llvm-0'])
  await compile(await (await import('../../src/main')).ready, FACT)
  await until(() => sentence() === LLVM_COPY.failed, 'the llvm view to say the load failed')
  expect(drawn(notice())).toBe(true)
  expect(retry()?.textContent).toBe(LLVM_COPY.retry)
  expect(retry()?.getAttribute('aria-label')).toBe(LLVM_COPY.retryName)
  expect(retry()?.title).toBe(LLVM_COPY.retryName)
  expect(drawn(retry())).toBe(true)
  expect(llvm().querySelector('.clif-row'), 'rows beside the failure').toBeNull()

  // HELD, so that the view's word for the load under way is certainly drawn, not raced.
  await commands.holdRequests(MATCH)
  await userEvent.click(retry() as HTMLButtonElement)
  await until(() => sentence() === LLVM_COPY.loading, 'the view to say it is loading')
  expect(retry(), 'Retry while loading').toBeNull()
  expect(document.activeElement, 'the focus handed to the listing’s toggle').toBe(
    llvm().querySelector('.panel[data-panel="listing"] .panel-toggle'),
  )
  await commands.releaseRequests()
  await until(() => llvm().querySelector('.clif-row') !== null, 'Retry to load the package and the view to list rows')
  expect(notice(), 'a notice beside the rows').toBeNull()
}, 30_000)
