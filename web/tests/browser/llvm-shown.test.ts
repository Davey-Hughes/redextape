import { afterAll, beforeAll, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { EXAMPLE } from './capped-steps'
import { capSessionWorkers, hearSessionWorkers } from './clif-fixture'
import { compile, host, mountAt, mounted, stepOfLine, stepTextOf, until } from './harness'
import { SOURCE_AND_LLVM, storeWorkspace } from './llvm-fixture'

/**
 * **AN LLVM VIEW COUNTS AS SHOWING ITS RUN**: with only an llvm view of the session open, `⏵` at the run's step cap
 * plays past it, on the capped worker, as `step-cap.test.ts`'s does with the TM view. The cap counts the loop's turns,
 * as the clif run's does, so the step it stops at is far past the cap's own number.
 */

const LLVM = 'llvm-0'
const control = <E extends HTMLElement>(selector: string): E =>
  host(LLVM)?.querySelector<E>(`.controls ${selector}`) as E
/** The step line at the step cap, the step it stopped at caught. */
const AT_CAP = /^step ([\d,]+) — stopped at the step cap$/

let capped: ReturnType<typeof capSessionWorkers>
let hearing: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  storeWorkspace(SOURCE_AND_LLVM)
  capped = capSessionWorkers()
  hearing = hearSessionWorkers()
  await mountAt(1280, 896)
  await compile(await (await import('../../src/main')).ready, EXAMPLE)
  await until(() => stepTextOf(LLVM) === 'step 0', 'the first frames of a run whose end is past the cap')
}, 60_000)

afterAll(() => {
  hearing.restore()
  capped.restore()
})

it('⏵ plays past the step cap with only an llvm view of the session open', async () => {
  expect(mounted(), 'precondition: no view but the source and an llvm view').toEqual(['source', LLVM])
  await userEvent.click(control('button.to-newest'))
  await until(() => AT_CAP.test(stepTextOf(LLVM)), 'the llvm view at the step cap')
  const cap = AT_CAP.exec(stepTextOf(LLVM))?.[1] ?? ''
  await userEvent.selectOptions(control<HTMLSelectElement>('select.speed'), '5000')
  await userEvent.click(control('button.play'))
  await until(() => stepOfLine(stepTextOf(LLVM)) > stepOfLine(`step ${cap}`), 'the llvm view to play past the cap')
  expect(stepTextOf(LLVM), 'the line past the cap').toMatch(/^step [\d,]+$/)
  await userEvent.click(control('button.play'))
}, 60_000)
