import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { PROGRAM_STORAGE_KEY, serializeProgram } from '../../src/program-store'
import { hearSessionWorkers } from './clif-fixture'
import {
  encodingShown,
  enterWidth,
  frames,
  linkAt,
  linkStatus,
  mountAt,
  mounted,
  segments,
  sourceLinked,
  stateIdle,
  toggle,
  until,
  widthShown,
} from './harness'

/**
 * **THE LINK LINE IS ABOUT THE PROGRAM, WHICHEVER VIEWS ARE SHOWN**: with no TM view on the page, a pin on a construct
 * that owns machine states says nothing of them, under the encoding and width the program was compiled at. The page
 * opens under `binary`, where `setup.ts` stores `unary`.
 */

const SRC = 'let x = 40; x + 2'
/** The width the results strip says the TM ran pinned at, or `auto` where it says none. */
const pinnedAt = () => / width (\d+) \(pinned\)$/.exec(segments()[2] ?? '')?.[1] ?? 'auto'
const linkedRows = () => document.querySelectorAll('[data-kind="tm"] .state-row.is-linked').length

let view: EditorView
let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  ear = hearSessionWorkers()
  localStorage.setItem(PROGRAM_STORAGE_KEY, serializeProgram({ text: SRC, encoding: 'binary' }))
  await mountAt(1280, 896)
  view = await (await import('../../src/main')).ready
  await until(() => stateIdle() && segments().length > 0, 'the first compile')
}, 30_000)

afterAll(() => ear.restore())

describe('the link line with the TM view closed', () => {
  it.each(['auto', '16'])(
    'says nothing of the machine for a construct that owns states, at width %s',
    async (width) => {
      expect(encodingShown(), 'precondition: the program’s encoding').toBe('binary')
      if (widthShown() !== width) {
        await enterWidth(width)
        await until(() => stateIdle() && pinnedAt() === width, `the run at width ${width}`)
      }
      linkAt(view, SRC.indexOf('x + 2') + 'x '.length)
      await until(() => linkedRows() > 0, 'precondition: the construct owns rows of the rule table')
      expect(linkStatus(), 'precondition: the line with the TM view shown').toBe('')

      await userEvent.click(toggle('tm'))
      try {
        await until(() => !mounted().includes('tm-0'), 'the TM view off the page')
        await frames()
        expect(sourceLinked(), 'precondition: the pin outlives the view').toBe('x + 2')
        expect(linkStatus(), 'after the view closed').toBe('')
        linkAt(view, SRC.indexOf('40'))
        await until(() => sourceLinked() === '40', 'precondition: another pin first')
        linkAt(view, SRC.indexOf('x + 2') + 'x '.length)
        await until(() => sourceLinked() === 'x + 2', 'precondition: a pin made with the view closed')
        expect(linkStatus(), 'for a pin made with it closed').toBe('')
      } finally {
        await userEvent.click(toggle('tm'))
        await until(() => document.querySelector('#views [data-kind="tm"]') !== null, 'the TM view back')
      }
    },
  )

  /** Until the compile is answered, the link index knows the states of the run before alone. */
  it('says nothing of it either while a compile at another width is awaited', async () => {
    linkAt(view, SRC.indexOf('x + 2') + 'x '.length)
    await until(() => linkedRows() > 0, 'precondition: the construct owns rows of the rule table')
    ear.hold()
    try {
      await enterWidth(widthShown() === 'auto' ? '16' : 'auto')
      await until(() => ear.kept().some((r) => r.kind === 'compiled'), 'the worker to answer the width')
      await userEvent.click(toggle('tm'))
      await until(() => !mounted().includes('tm-0'), 'the TM view off the page')
      await frames()
      expect(sourceLinked(), 'precondition: the pin stays till the answer').toBe('x + 2')
      expect(linkStatus()).toBe('')
    } finally {
      await ear.release()
      await userEvent.click(toggle('tm'))
      await until(() => document.querySelector('#views [data-kind="tm"]') !== null, 'the TM view back')
    }
  })
})
