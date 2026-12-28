import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { NOTICE_MS } from '../../src/notice'
import { PROGRAM_STORAGE_KEY } from '../../src/program-store'
import { serializeWorkspace } from '../../src/workspace'
import { pickExample } from './examples-fixture'
import {
  chooseEncoding,
  drag,
  encodingShown,
  enterWidth,
  fourViewWorkspace,
  lineOf,
  noticeEl,
  noticeElText,
  outside,
  pickBinding,
  retype,
  SHELL,
  sourceBeside,
  splitSame,
  stateIdle,
  storedLayout,
  tmLeaves,
  tmViewHost,
  until,
} from './harness'
import { flagsInput, pressUndo } from './own-flags-fixture'

/**
 * **A REFUSED WRITE OF THE WORKSPACE IS REPORTED ONLY FOR A VIEW'S FLAGS THAT A PERSON CHANGED**, as a refused program
 * is (Plan 7 part 6a spec §4.3 and row 17, which `program-quota.test.ts` holds for an edit), and only while they differ
 * from what a reload would restore. A size, a place or a panel is a preference, and its refusal is silent. ONE MOUNT
 * FOR THE FILE, for the reason `app.test.ts` gives.
 */

/** The keys whose writes throw, what they throw, and the keys refused, in order. */
let refuse: readonly string[] = []
let thrown = 'QuotaExceededError'
const refused: string[] = []
const passthroughSetItem = localStorage.setItem.bind(localStorage)
localStorage.setItem = (key: string, value: string): void => {
  if (refuse.includes(key)) {
    refused.push(key)
    throw new DOMException('refused', thrown)
  }
  passthroughSetItem(key, value)
}

const FLAGS_LINE = 'the compile flags are not being saved — this browser’s storage for this site is full'
const BLOCKED_LINE = 'the compile flags are not being saved — this browser’s storage for this site is blocked'
const PROGRAM_LINE = 'the program is not being saved — this browser’s storage for this site is full'
const BOTH_LINE = 'the program and the compile flags are not being saved — this browser’s storage for this site is full'

let view: EditorView

const sizes = () => JSON.stringify(storedLayout<{ panelSizes?: unknown }>().panelSizes ?? {})
/** Drag the boundary over the TM view's state diagram by `dy`, which changes nothing but its panels' sizes. */
const resize = (dy: number) =>
  drag(tmViewHost(), tmViewHost().querySelector('[data-panel="diagram"] > .panel-header') as HTMLElement, dy)
/** Make `change`, and expect its write of the workspace to be refused. */
async function layoutRefused(change: () => Promise<void>): Promise<void> {
  const from = refused.length
  await change()
  expect(refused.slice(from), 'precondition: the write was refused').toContain(LAYOUT_STORAGE_KEY)
}
/** Wait for the notice on the line now, which covers the resting one, to end. */
async function noticeOver(): Promise<void> {
  const said = noticeElText()
  expect(said, 'precondition: a notice is on the line').not.toBe('')
  await until(() => noticeElText() !== said, 'the notice to end', NOTICE_MS + 4000)
}

beforeAll(async () => {
  await page.viewport(1280, 896)
  const tree = sourceBeside('tm-0', 'tm')
  const flags = { 'tm-0': { kind: 'tm', line: '--encoding unary' } } as const
  localStorage.setItem(LAYOUT_STORAGE_KEY, serializeWorkspace({ ...fourViewWorkspace(), tree, focused: 'tm-0', flags }))
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(() => stateIdle() && tmViewHost().querySelector('.state-table .state-row') !== null, 'the rules drawn')
  await document.fonts.ready
})

describe('a write of the workspace refused by storage', () => {
  it('says nothing where only a panel’s size changed', async () => {
    refuse = [LAYOUT_STORAGE_KEY]
    const before = sizes()
    await layoutRefused(() => resize(-40))
    expect(noticeEl().hidden).toBe(true)
    refuse = []
    await resize(-20)
    expect(sizes(), 'precondition: the gesture changes a size').not.toBe(before)
  })

  it('says that the flags are not being saved once a view’s change, moving nothing', async () => {
    refuse = [LAYOUT_STORAGE_KEY]
    // THE RESULTS LINE APART, which is as wide as what it says of the new run.
    const around = () => ({ ...outside('tm-0'), results: [] })
    const before = around()
    await layoutRefused(() => chooseEncoding('binary'))
    expect(noticeElText()).toBe(FLAGS_LINE)
    expect(lineOf(), 'precondition: a reload would lose the choice').toBe('--encoding unary')
    expect(around()).toEqual(before)
  })

  it('goes on saying so over a refused size', async () => {
    await layoutRefused(() => resize(20))
    expect(noticeElText()).toBe(FLAGS_LINE)
  })

  it('takes it back once the flags are those a reload would restore', async () => {
    await layoutRefused(() => chooseEncoding('unary'))
    expect(noticeEl().hidden).toBe(true)
  })

  it('says that storage is blocked where the browser withholds it, until a later write is taken, of a size too', async () => {
    thrown = 'SecurityError'
    await layoutRefused(() => chooseEncoding('binary'))
    expect(noticeElText()).toBe(BLOCKED_LINE)
    refuse = []
    await resize(-20)
    expect(noticeEl().hidden).toBe(true)
    expect(lineOf()).toBe('--encoding binary')
  })

  it('has one line for the program and the flags, which then names the one still not saved', async () => {
    refuse = [LAYOUT_STORAGE_KEY, PROGRAM_STORAGE_KEY]
    thrown = 'QuotaExceededError'
    await layoutRefused(() => chooseEncoding('unary'))
    expect(noticeElText()).toBe(FLAGS_LINE)
    retype(view, 'let x = 1;\nx + 1\n')
    await until(() => noticeElText() === BOTH_LINE, 'the line for both')
    expect(document.querySelectorAll('.notice-text')).toHaveLength(1)
    refuse = [PROGRAM_STORAGE_KEY]
    await resize(20)
    expect(noticeElText()).toBe(PROGRAM_LINE)
  })

  it('says so again once an undo puts back flags that an example picked had taken out', async () => {
    refuse = []
    retype(view, 'let x = 3;\nx + 1\n')
    await until(() => noticeEl().hidden === true, 'precondition: all is saved')
    refuse = [LAYOUT_STORAGE_KEY]
    await layoutRefused(() => enterWidth('16'))
    expect(noticeElText()).toBe(FLAGS_LINE)
    await layoutRefused(() => pickExample('fact'))
    expect(flagsInput('tm-0').value, 'precondition: the flags a reload would restore').toBe(lineOf())
    await layoutRefused(() => pressUndo())
    await noticeOver()
    expect(flagsInput('tm-0').value, 'precondition: the width is back').toBe(`${lineOf()} --field-width 16`)
    expect(noticeElText()).toBe(FLAGS_LINE)
  }, 30_000)

  it('says so again once a view is switched back to the kind its flags are for', async () => {
    await layoutRefused(async () => pickBinding('tm-0', 'lambda'))
    await until(() => tmLeaves().length === 0, 'the switch')
    await until(() => noticeEl().hidden === true, 'no view to be at flags of its own', NOTICE_MS + 4000)
    await layoutRefused(async () => pickBinding('tm-0', 'tm'))
    await until(() => tmLeaves().length === 1, 'the switch back')
    await noticeOver()
    expect(flagsInput('tm-0').value, 'precondition: its flags are back').toBe(`${lineOf()} --field-width 16`)
    expect(noticeElText()).toBe(FLAGS_LINE)
    refuse = []
    await resize(20)
    expect(noticeEl().hidden).toBe(true)
  }, 30_000)

  it('says nothing of a line that a split gives the new view', async () => {
    refuse = []
    retype(view, 'let x = 2;\nx + 1\n')
    await until(() => noticeEl().hidden === true, 'precondition: all is saved')
    refuse = [LAYOUT_STORAGE_KEY]
    await layoutRefused(async () => splitSame('tm-0', 'row'))
    await until(() => tmLeaves().length === 2, 'the split')
    await noticeOver()
    expect(encodingShown(), 'precondition: the line of the view it was split from').toBe('unary')
    expect(noticeEl().hidden).toBe(true)
  }, 30_000)
})
