import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import { LLVM_COPY } from '../../src/llvm-view'
import { hearSessionWorkers } from './clif-fixture'
import { mountAt, mounted, until } from './harness'
import {
  LLVM_MATCH,
  llvmNotice,
  llvmView,
  rxmGoesOn,
  SOURCE_RXM_AND_LLVM,
  storeWorkspace,
  stub,
  TRAP,
} from './llvm-fixture'

/**
 * An llvm view whose package traps as it builds its stepper (LLVM IR view design §4, *With no rows*): it says the
 * package stopped with an error, not that the program was refused, and offers no Retry, since loading again would load
 * the same package. **A FILE ALONE**, for `llvm-app-failed.test.ts`'s reason: the stub must answer this page's first
 * load.
 */

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  storeWorkspace(SOURCE_RXM_AND_LLVM)
  ear = hearSessionWorkers()
  await commands.stubRequest(LLVM_MATCH, stub(TRAP))
  await mountAt(1600, 896)
}, 30_000)

afterAll(async () => {
  ear.restore()
  await commands.stubRequest(LLVM_MATCH, null)
})

it('says the package stopped with an error, and lists no rows, and the rxm view goes on', async () => {
  expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'rxm-0', 'llvm-0'])
  await until(() => llvmNotice() === LLVM_COPY.trapped.writing, 'the llvm view to say the trap')
  expect(llvmNotice()).toBe('llvm could not be written: the package stopped with an error.')
  expect(llvmView().querySelector('.clif-row')).toBeNull()
  expect(llvmView().querySelector('button.llvm-retry'), 'no Retry for a trap').toBeNull()
  await rxmGoesOn()
}, 30_000)
