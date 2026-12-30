import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { LLVM_COPY } from '../../src/llvm-view'
import { hearSessionWorkers, LOOP, repliesOf, requestsOf } from './clif-fixture'
import { compile, host, mountAt, mounted, resultsText, stepTextOf, until } from './harness'
import {
  LLVM_MATCH,
  llvmNotice,
  llvmView,
  rxmGoesOn,
  SOURCE_RXM_AND_LLVM,
  stepping,
  storeWorkspace,
} from './llvm-fixture'

/**
 * An llvm stepper that throws once its module is listed and its run recorded in part (LLVM stepper design, *What the
 * view shows*): the view says that the run stopped, not that the module could not be written, and the page's other runs
 * and the next program's llvm run go on. **A FILE ALONE**, for `llvm-app-failed.test.ts`'s reason: the stub must answer
 * this page's first load.
 */

const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''
/** `LOOP` at 10,000 iterations, whose first fill ends far short of its run's end. */
const LONG = LOOP.replace('1000000', '10000')
/**
 * The steps a stepper takes before it throws: past `LONG`'s first fill and short of its run's end, so the fill comes
 * whole and a run on past it meets the throw, and past the whole of `fact`'s run.
 */
const THROW_AT = 60_000

let ear: ReturnType<typeof hearSessionWorkers>
let view: EditorView

beforeAll(async () => {
  storeWorkspace(SOURCE_RXM_AND_LLVM)
  ear = hearSessionWorkers()
  await commands.stubRequest(LLVM_MATCH, stepping({ throws: ['step', THROW_AT] }))
  await mountAt(1600, 896)
  view = await (await import('../../src/main')).ready
}, 30_000)

afterAll(async () => {
  ear.restore()
  await commands.stubRequest(LLVM_MATCH, null)
})

it('says that the run stopped when its stepper throws as ⏭ runs it on, and the rxm view and the next program go on', async () => {
  expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'rxm-0', 'llvm-0'])
  const mark = ear.heard.length
  await compile(view, LONG)
  // NO LENGTH: the run's end is past what is recorded, and the startup program's line has one.
  await until(() => stepTextOf('llvm-0') === 'step 0' && resultsText().includes('llvm'), 'the loop’s first fill')
  const [gen] = repliesOf(ear.heard.slice(mark), 'compiled').map((r) => r.gen)
  const steps = repliesOf(ear.heard.slice(mark), 'frames').flatMap((r) =>
    r.leg === 'llvm' && r.gen === gen ? r.frames.map((f) => f.step) : [],
  )
  expect(steps.at(-1), 'precondition: the first fill ends short of the throw').toBeLessThan(THROW_AT)
  expect(llvmView().querySelector('.clif-row'), 'precondition: its module listed').not.toBeNull()

  const pressed = ear.heard.length
  await userEvent.click(host('llvm-0')?.querySelector('.controls button.to-newest') as HTMLElement)
  await until(() => requestsOf(ear.heard.slice(pressed), 'run').length > 0, 'the run ⏭ posts at the fill’s stop')
  await until(() => llvmNotice() === LLVM_COPY.trapped.running, 'the llvm view to say that its run stopped')
  expect(llvmNotice()).toBe('The llvm run stopped: its package stopped with an error.')
  expect(llvmView().querySelector('.clif-row'), 'rows of a run that is gone').toBeNull()
  expect(llvmView().querySelector('button.llvm-retry'), 'no Retry for a trap').toBeNull()
  expect(resultsText(), 'the readout once the stepper is dropped').not.toContain('llvm')
  await rxmGoesOn()

  await compile(view, FACT)
  await until(() => stepTextOf('llvm-0') === 'step 0 of 388', 'the next program’s run')
  expect(llvmNotice(), 'a notice beside the rows').toBeNull()
  expect(llvmView().querySelectorAll('.clif-row.is-next')).toHaveLength(1)
}, 60_000)
