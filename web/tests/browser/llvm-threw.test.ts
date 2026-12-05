import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { LLVM_COPY } from '../../src/llvm-view'
import { hearSessionWorkers } from './clif-fixture'
import { compile, host, mountAt, mounted, until } from './harness'
import { SOURCE_AND_LLVM, storeWorkspace, stub, TRAP } from './llvm-fixture'

/**
 * An llvm view whose package traps as it writes (LLVM IR view design §4, *With no rows*): it says the package stopped
 * with an error, not that the program was refused, and offers no Retry, since loading again would load the same
 * package. **A FILE ALONE**, for `llvm-app-failed.test.ts`'s reason: the stub must answer this page's first load.
 */

const MATCH = 'pkg-llvm/redextape_llvm_wasm'
const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''

let ear: ReturnType<typeof hearSessionWorkers>
const llvm = () => host('llvm-0') as HTMLElement
const notice = () => llvm().querySelector<HTMLElement>('p.clif-notice')

beforeAll(async () => {
  storeWorkspace(SOURCE_AND_LLVM)
  ear = hearSessionWorkers()
  await commands.stubRequest(MATCH, stub(TRAP))
  await mountAt(1280, 896)
}, 30_000)

afterAll(async () => {
  ear.restore()
  await commands.stubRequest(MATCH, null)
})

it('says the package stopped with an error, and lists no rows', async () => {
  expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'llvm-0'])
  await compile(await (await import('../../src/main')).ready, FACT)
  await until(() => notice()?.textContent === LLVM_COPY.trapped, 'the llvm view to say the trap')
  expect(notice()?.textContent).toBe('llvm could not be written: the package stopped with an error.')
  expect(llvm().querySelector('.clif-row')).toBeNull()
  expect(llvm().querySelector('button.llvm-retry'), 'no Retry for a trap').toBeNull()
}, 30_000)
