import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import { LLVM_COPY } from '../../src/llvm-view'
import { hearSessionWorkers } from './clif-fixture'
import { mountAt, mounted, until } from './harness'
import {
  LLVM_MATCH,
  llvmNotice,
  llvmView,
  REFUSAL,
  rxmGoesOn,
  SOURCE_RXM_AND_LLVM,
  storeWorkspace,
  stub,
} from './llvm-fixture'

/**
 * An llvm view whose writer refuses the program (LLVM IR view design §4, *With no rows*): it says so, with the
 * writer's reason. **THE REFUSAL IS A STUBBED PACKAGE, NOT A PROGRAM**: no program `pkg/` compiles is one the writer
 * refuses (`llvm-fixture.ts`'s `REFUSAL`).
 * **A FILE ALONE**, for `llvm-app-failed.test.ts`'s reason: the stub must answer this page's first load.
 */

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  storeWorkspace(SOURCE_RXM_AND_LLVM)
  ear = hearSessionWorkers()
  await commands.stubRequest(LLVM_MATCH, stub(JSON.stringify(REFUSAL)))
  await mountAt(1600, 896)
}, 30_000)

afterAll(async () => {
  ear.restore()
  await commands.stubRequest(LLVM_MATCH, null)
})

it('says the writer’s refusal, and lists no rows, and the rxm view goes on', async () => {
  expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'rxm-0', 'llvm-0'])
  await until(() => llvmNotice() === LLVM_COPY.declined(REFUSAL), 'the llvm view to say the refusal')
  expect(llvmNotice()).toBe(`No llvm for this program: ${REFUSAL}`)
  expect(llvmView().querySelector('.clif-row')).toBeNull()
  expect(llvmView().querySelector('button.llvm-retry'), 'no Retry for a refusal').toBeNull()
  await rxmGoesOn()
}, 30_000)
