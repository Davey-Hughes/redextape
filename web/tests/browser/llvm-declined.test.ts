import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { LLVM_COPY } from '../../src/llvm-view'
import { hearSessionWorkers } from './clif-fixture'
import { compile, host, mountAt, mounted, until } from './harness'
import { REFUSAL, SOURCE_AND_LLVM, storeWorkspace, stub } from './llvm-fixture'

/**
 * An llvm view whose writer refuses the program (LLVM IR view design §4, *With no rows*): it says so, with the
 * writer's reason. **THE REFUSAL IS A STUBBED PACKAGE, NOT A PROGRAM**: no program `pkg/` compiles is one the writer
 * refuses (`llvm-fixture.ts`'s `REFUSAL`).
 * **A FILE ALONE**, for `llvm-app-failed.test.ts`'s reason: the stub must answer this page's first load.
 */

const MATCH = 'pkg-llvm/redextape_llvm_wasm'
const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''

let ear: ReturnType<typeof hearSessionWorkers>
const llvm = () => host('llvm-0') as HTMLElement
const notice = () => llvm().querySelector<HTMLElement>('p.clif-notice')

beforeAll(async () => {
  storeWorkspace(SOURCE_AND_LLVM)
  ear = hearSessionWorkers()
  await commands.stubRequest(MATCH, stub(JSON.stringify(REFUSAL)))
  await mountAt(1280, 896)
}, 30_000)

afterAll(async () => {
  ear.restore()
  await commands.stubRequest(MATCH, null)
})

it('says the writer’s refusal, and lists no rows', async () => {
  expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'llvm-0'])
  await compile(await (await import('../../src/main')).ready, FACT)
  await until(() => notice()?.textContent === LLVM_COPY.declined(REFUSAL), 'the llvm view to say the refusal')
  expect(notice()?.textContent).toBe(`No llvm for this program: ${REFUSAL}`)
  expect(llvm().querySelector('.clif-row')).toBeNull()
  expect(llvm().querySelector('button.llvm-retry'), 'no Retry for a refusal').toBeNull()
}, 30_000)
