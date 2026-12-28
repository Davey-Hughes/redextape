import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { n } from '../../src/format'
import { PROGRAM_STORAGE_KEY } from '../../src/program-store'
import { programBeforeFlags } from '../program-before-flags'
import { STEP_CAP as CAP, capStopLine, EXAMPLE } from './capped-steps'
import { capSessionWorkers, hearSessionWorkers } from './clif-fixture'
import { host, mounted, SHELL, stateIdle, stepOfLine, stepTextOf, until } from './harness'
import { SOURCE_AND_LLVM, storeWorkspace } from './llvm-fixture'

/**
 * **AN LLVM VIEW COUNTS AS SHOWING THE RXM LEG** (LLVM IR view design §6, *Shown*): with only an llvm view of the
 * session open, ⏵ at the rxm cap stop plays past the cap, on the capped worker, as `step-cap.test.ts`'s ⏵ does with
 * the TM view.
 */

const LLVM = 'llvm-0'
const play = () => host(LLVM)?.querySelector('.controls button.play') as HTMLButtonElement
const toEnd = () => host(LLVM)?.querySelector('.controls button.to-newest') as HTMLButtonElement
const speed = () => host(LLVM)?.querySelector('.controls select.speed') as HTMLSelectElement

let view: EditorView
let capped: ReturnType<typeof capSessionWorkers>
let hearing: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  storeWorkspace(SOURCE_AND_LLVM)
  // `setup.ts` STORES ITS PROGRAM UNDER UNARY, AND EXAMPLE'S RUNS GO PAST THE CAP UNDER BINARY. With no TM view on the
  // page there is no `⋯` menu to choose the encoding in, so the program is stored under binary.
  localStorage.setItem(PROGRAM_STORAGE_KEY, programBeforeFlags({ text: 'let x = 40; x + 2', encoding: 'binary' }))
  capped = capSessionWorkers()
  hearing = hearSessionWorkers()
  await page.viewport(1280, 896)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(stateIdle, 'the stored program’s run under binary')
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: EXAMPLE } })
  await until(() => !stateIdle(), 'the compile to start')
  await until(stateIdle, 'the compile to finish')
}, 60_000)

afterAll(() => {
  hearing.restore()
  capped.restore()
})

it('⏵ plays past the rxm cap with only an llvm view of the session open', async () => {
  expect(mounted(), 'precondition: no rxm view, an llvm view').toEqual(['source', LLVM])
  await userEvent.click(toEnd())
  await until(() => stepTextOf(LLVM) === capStopLine(CAP), 'the llvm view at the rxm cap stop')
  await userEvent.selectOptions(speed(), '5000')
  await userEvent.click(play())
  await until(() => stepOfLine(stepTextOf(LLVM)) > CAP, 'the llvm view to play past the cap')
  expect(stepTextOf(LLVM), 'the line past the cap').toMatch(new RegExp(`^step [\\d,]+ of ${n(CAP)}\\+`))
  await userEvent.click(play())
})
