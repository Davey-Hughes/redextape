import { afterEach, describe, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { TM_RADIUS } from '../../src/protocol'
import type { TmProgram, TmState } from '../../src/types'
import { symbolicFrame, symbolicProgram, tapeNamesOf } from '../node/tm-machines'
import { controlState, frames } from './harness'
import { mountTmFixture } from './tm-fixture'

/**
 * The rows of a symbolic machine's named cells under classic scroll bars, which take their width out of the box they
 * scroll: `SCROLLBAR_FILES` in vite.config.ts runs this file in a Chromium that draws them. A row past 5 lines has a
 * bar at its side; one that came or went as a run steps would move the cells onto other lines.
 */

let host: HTMLElement | undefined
afterEach(() => host?.remove())

/** `program` in a view `width` px wide, and what a frame of it draws in the row `label`. */
async function mounted(program: TmProgram, width: number, label: string) {
  await page.viewport(1000, 700)
  const fixture = mountTmFixture(program, tapeNamesOf(program), { width, height: 500 })
  host = fixture.host
  const rowOf = (name: string) =>
    [...fixture.host.querySelectorAll<HTMLElement>('.tapes > .tape')].find(
      (row) => row.querySelector('.tape-label')?.textContent === name,
    ) as HTMLElement
  const seen = async (state: TmState, before: TmState | null = null) => {
    fixture.pane.render(state, controlState(true, 'step 0 of 1'), before)
    await frames()
    const row = rowOf(label).querySelector('.cells') as HTMLElement
    const inner = row.getBoundingClientRect().left + row.clientWidth
    const cells = [...row.querySelectorAll('.reg')].map((cell) => cell.getBoundingClientRect())
    return {
      side: row.offsetWidth - row.clientWidth,
      foot: row.offsetHeight - row.clientHeight,
      clear: cells.every((cell) => cell.right <= inner + 0.5),
      cells: cells.map(({ left, top }) => [left, top + row.scrollTop]),
      below: rowOf('work').getBoundingClientRect().top,
    }
  }
  return seen
}

const VALUES = ['3', '18446744073709551615', '-9', '_']
const registers = (length: number) => Array.from({ length }, (_, i) => `r${i}`)

describe('the regs row under classic scroll bars', () => {
  it.each([
    ['none', 40, 600],
    ['one', 40, 320],
    ['none', 3, 320],
  ])('has %s for the whole of a run, with %i registers in a %i px view', async (bar, count, width) => {
    const names = registers(count)
    const program = symbolicProgram(['rr', ...names], [[names.at(-1) as string], ['r0']])
    const seen = await mounted(program, width, 'regs')
    const first = await seen(symbolicFrame(program, 0))
    expect(first.side >= 10, 'a bar at its side').toBe(bar === 'one')
    expect({ foot: first.foot, clear: first.clear }).toEqual({ foot: 0, clear: true })
    for (const value of VALUES) {
      const all = Object.fromEntries(['rr', ...names, 'pairs', 'boxes'].map((name) => [name, value]))
      for (const step of [1, 2]) {
        const now = await seen(symbolicFrame(program, step, all), symbolicFrame(program, step - 1))
        expect(now, `holding ${value}, at step ${step}`).toEqual(first)
      }
    }
  })
})

/** The row's own bar narrows its cells below what a view as wide leaves them without one. */
describe('the tooltips of the regs row under classic scroll bars', () => {
  it.each([154, 140, 120])('are the whole of every value cut, in a %i px view', async (width) => {
    await page.viewport(1000, 900)
    const names = ['rr', ...registers(39)]
    const program = symbolicProgram(names, [[]])
    const fixture = mountTmFixture(program, tapeNamesOf(program), { width, height: 500 })
    host = fixture.host
    fixture.pane.setResult(true, false)
    let cut = 0
    for (let digits = 1; digits <= 10; digits++) {
      const value = '9'.repeat(digits)
      const holds = Object.fromEntries([...names, 'pairs', 'boxes'].map((name) => [name, value]))
      fixture.pane.render(symbolicFrame(program, 1, holds), controlState(true, 'step 1 of 1'), null)
      await frames()
      const row = fixture.host.querySelector('.tapes .cells') as HTMLElement
      expect(row.offsetWidth - row.clientWidth, 'precondition: a bar at its side').toBeGreaterThanOrEqual(10)
      const side = row.getBoundingClientRect().left + row.clientWidth
      for (const cell of row.querySelectorAll<HTMLElement>('.reg')) {
        const [name, box] = [cell.querySelector('.reg-name') as HTMLElement, cell.querySelector('.cell') as HTMLElement]
        const text = document.createRange()
        text.selectNodeContents(box)
        const { paddingLeft, paddingRight } = getComputedStyle(box)
        const room = box.clientWidth - Number.parseFloat(paddingLeft) - Number.parseFloat(paddingRight)
        const at = `${name.textContent} holding ${value}`
        if (text.getBoundingClientRect().width > room + 1) {
          cut += 1
          expect(cell.title, `${at}, cut`).toBe(value)
        }
        const { left, right } = cell.getBoundingClientRect()
        expect(right, `${at}: clear of the bar`).toBeLessThanOrEqual(side + 0.5)
        expect(name.getBoundingClientRect().left, `${at}: its name in its cell`).toBeGreaterThanOrEqual(left - 0.5)
      }
    }
    expect(cut, 'precondition: values cut').toBeGreaterThan(0)
  })
})

describe('a shared tape’s row under classic scroll bars', () => {
  it.each([
    ['none', 744],
    ['one', 320],
  ])('has %s as the head crosses 60 registers, in a %i px view', async (bar, width) => {
    const names = registers(60)
    const program = symbolicProgram(['rr'], [[]], names)
    const seen = await mounted(program, width, 'shared')
    const at = (head: number, value: string) => {
      const from = Math.max(0, head - TM_RADIUS)
      const window = names.slice(from, head + TM_RADIUS + 1).map(() => value)
      return symbolicFrame(program, 0, { shared: [window.join(' '), from, head] })
    }
    const first = await seen(at(0, '0'))
    expect(first.side >= 10, 'a bar at its side').toBe(bar === 'one')
    expect({ foot: first.foot, clear: first.clear }).toEqual({ foot: 0, clear: true })
    for (const [i, value] of VALUES.entries()) {
      const head = [59, 30, 1, 45][i] as number
      expect(await seen(at(head, value)), `the head at ${head}, holding ${value}`).toEqual(first)
    }
  })
})
