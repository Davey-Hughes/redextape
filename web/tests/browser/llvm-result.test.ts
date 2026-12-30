import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { hearSessionWorkers } from './clif-fixture'
import { compile, host, mountAt, outside, panelToggle, stepTextOf, until } from './harness'
import { SOURCE_AND_LLVM, storeWorkspace } from './llvm-fixture'

/**
 * The llvm view's panels in the app: they open as the workspace stored them, open or closed and at their shares. And the
 * result of its run: at the last step of countdown(4) the view marks the temporary main returned and lights the list's
 * four cells, at the step before neither, with nothing outside the view moved.
 */

const COUNTDOWN = EXAMPLES.find((e) => e.id === 'countdown')?.text ?? ''
const view = () => host('llvm-0') as HTMLElement
const press = (label: string) =>
  userEvent.click(view().querySelector(`.controls button[aria-label="${label}"]`) as HTMLElement)
const marks = () => [...view().querySelectorAll('.rxm-register.is-result dt')].map((dt) => dt.textContent)
const lit = () => view().querySelectorAll('.rxm-cell-line.is-result').length
const steps = () => /^step ([\d,]+) of ([\d,]+)$/.exec(stepTextOf('llvm-0'))?.slice(1) ?? []
const run = async (src: string) => {
  await compile(await (await import('../../src/main')).ready, src)
  await until(() => steps()[0] === '0', 'the llvm view to record its run')
}
const toEnd = async () => {
  await press('to the end')
  await until(() => steps()[0] !== undefined && steps()[0] === steps()[1], 'the llvm view at its last step')
}

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  storeWorkspace(SOURCE_AND_LLVM, {
    panels: { 'llvm-0': { stack: false } },
    panelSizes: { 'llvm-0': { listing: 1, machine: 2 } },
  })
  ear = hearSessionWorkers()
  await mountAt(1280, 896)
}, 30_000)

afterAll(() => ear.restore())

describe('the llvm view’s panels in the app', () => {
  it('open as the workspace stored them, closed and at their shares', () => {
    const open = ['listing', 'values', 'stack', 'heap'].map((n) => panelToggle(view(), n).getAttribute('aria-expanded'))
    expect(open).toEqual(['true', 'true', 'false', 'true'])
    const height = (selector: string) => view().querySelector(selector)?.getBoundingClientRect().height ?? 0
    expect(height('.rxm-machine') / height('.panel[data-panel="listing"]'), 'the row’s share').toBeCloseTo(2, 1)
  })
})

describe('the result of an llvm run in the app', () => {
  it('is marked at the last step alone, its list lit, with nothing outside the view moved', async () => {
    await run(COUNTDOWN)
    expect([marks(), lit()], 'at step 0').toEqual([[], 0])
    await toEnd()
    await until(() => marks().length > 0, 'the result marked')
    expect([marks(), lit()]).toEqual([['%rr.v'], 4])
    const end = outside('llvm-0')
    await press('one step back')
    await until(() => marks().length === 0, 'the step before the end')
    expect(lit()).toBe(0)
    expect(outside('llvm-0')).toEqual(end)
  }, 30_000)
})
