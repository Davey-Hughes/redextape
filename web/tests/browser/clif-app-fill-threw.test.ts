import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands, page, userEvent } from 'vitest/browser'
import {
  CLIF_MATCH,
  clifLoads,
  clifNotice,
  hearSessionWorkers,
  LOOP_SHORT,
  repliesOf,
  THROWN,
  throwing,
  viewRequestsOf,
} from './clif-fixture'
import { compile, host, PREFIX, resultsText, SHELL, until } from './harness'

/**
 * A CLIF stepper that throws as its first fill records: the CLIF view says why, and with no `result` to come for the
 * fill, the readout says nothing of the CLIF leg. **A FILE ALONE**, for
 * `clif-app-failed.test.ts`'s reason: the session worker keeps the package it loads, so the stub must answer this page's
 * first load.
 */

let ear: ReturnType<typeof hearSessionWorkers>
let view: EditorView

beforeAll(async () => {
  ear = hearSessionWorkers()
  await page.viewport(1280, 1600)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await compile(view, LOOP_SHORT)
}, 30_000)

afterAll(async () => {
  ear.restore()
  await commands.stubRequest(CLIF_MATCH, null)
})

it('says why when the CLIF stepper throws as its first fill records, with no result to come', async () => {
  expect(clifLoads(ear.heard), 'precondition: no clif load was asked for or started before the stub was set').toEqual(
    [],
  )
  // THE THIRD STEP THROWS, inside the first chunk, which is posted whole or not at all.
  await commands.stubRequest(CLIF_MATCH, throwing('step', 3))
  const mark = ear.heard.length
  await userEvent.keyboard(PREFIX)
  await userEvent.keyboard('5')
  await until(() => host('clif-0') !== null, 'the view keys and 5 to show a CLIF view')
  await until(
    () => viewRequestsOf(ear.heard.slice(mark), 'clif').some((r) => r.kind === 'ensure-leg'),
    'the clif request 5 posts',
  )
  await until(
    () => clifNotice() === `No clif for this program: ${THROWN}`,
    'the CLIF view to say what the stepper threw',
  )
  await ear.caughtUp()
  expect(repliesOf(ear.heard.slice(mark), 'result'), 'precondition: the fill that threw posted no result').toEqual([])
  expect(resultsText(), 'the readout once the stepper is dropped').not.toContain('clif')
}, 30_000)
