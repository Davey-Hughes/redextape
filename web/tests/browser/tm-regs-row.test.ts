import { afterEach, beforeAll, describe, expect, it, onTestFinished } from 'vitest'
import { cdp, page, userEvent } from 'vitest/browser'
import init, { compile } from '../../../pkg/redextape_wasm.js'
import { TM_RADIUS } from '../../src/protocol'
import { restoreScroll } from '../../src/state-table'
import type { TmProgram, TmState } from '../../src/types'
import {
  ONE_RULE_PROGRAM,
  SUM_FRAMES,
  SYMBOLIC_SUM,
  symbolicFrame,
  symbolicProgram,
  tapeNamesOf,
  tmStateOf,
} from '../node/tm-machines'
import { chromiumOnly } from './engine'
import { example } from './examples-fixture'
import { controlState, frames } from './harness'
import { mountTmFixture } from './tm-fixture'

/**
 * A symbolic machine's tapes in the TM view (`docs/superpowers/specs/2026-12-18-symbolic-tm-design.md`, *Web*): the
 * tapes of one cell, a register's or a count's each, in one row of named cells; a tape several registers share as a row
 * of its own; and the others as a character machine's are drawn. The named cells of both rows wrap onto lines, in
 * columns of one width, and none ever moves.
 */

/** The class of the views built by hand, which each case removes. */
const FIXTURE = 'tm-regs-row-fixture'
/** The largest number a cell holds, 20 digits. */
const WIDEST = '18446744073709551615'
/** What a register holds in turn, of each length and sign, and the blank and the nothing a cell can show as well. */
const HELD = ['0', '333', '-99', '4444', '99999', '-9999', WIDEST, '-9223372036854775808', '_', '', '7']
/** `rr` and `r0` to `r38`: with the two counts, 9 lines of a 320 px view's 5 columns, and 4 of a 600 px one's 11. */
const FORTY = ['rr', ...Array.from({ length: 39 }, (_, i) => `r${i}`)]

const mount = (program: TmProgram, width = 600) => {
  const fixture = mountTmFixture(program, tapeNamesOf(program), { width, height: 500 })
  fixture.host.classList.add(FIXTURE)
  return fixture
}
/** `state` drawn after `before`, and the frames after it, where the scroll events of the draw's writes are heard. */
const drawn = async (
  pane: ReturnType<typeof mount>['pane'],
  state: TmState | undefined,
  before: TmState | null | undefined = null,
): Promise<void> => {
  pane.render(state ?? null, controlState(true, `step ${state?.step} of 9`), before)
  await frames()
}

const rows = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('.tapes > .tape')]
const labelOf = (row: HTMLElement) => row.querySelector('.tape-label') as HTMLElement
const rowOf = (host: HTMLElement, label: string) =>
  rows(host).find((row) => labelOf(row).textContent === label) as HTMLElement
const boxOf = (host: HTMLElement, label: string) => rowOf(host, label).querySelector('.cells') as HTMLElement
const cellsOf = (host: HTMLElement, label: string) => [...rowOf(host, label).querySelectorAll<HTMLElement>('.reg')]
const nameIn = (cell: HTMLElement) => cell.querySelector('.reg-name') as HTMLElement
const valueIn = (cell: HTMLElement) => cell.querySelector('.cell') as HTMLElement
const namesIn = (host: HTMLElement, label: string) => cellsOf(host, label).map((cell) => nameIn(cell).textContent)
const register = (host: HTMLElement, name: string) =>
  cellsOf(host, 'regs').find((cell) => nameIn(cell).textContent === name) as HTMLElement
const rect = (el: HTMLElement) => el.getBoundingClientRect()
/** Each of a row's cells by its name: its box, and its name's right edge. */
const places = (host: HTMLElement, label: string) =>
  cellsOf(host, label).map((cell) => {
    const { left, top, width, height } = rect(cell)
    return { name: nameIn(cell).textContent, left, top, width, height, nameRight: rect(nameIn(cell)).right }
  })
/** Each step of the `sum-to` example's run, and its program. */
const sumTo = async (): Promise<{ program: TmProgram; states: TmState[] }> => {
  await init()
  const { session } = compile(example('sum-to').text, 'symbolic') as {
    session: { tmProgram(): TmProgram; tmState(radius: number): TmState; stepTm(): boolean; free(): void }
  }
  const [program, states] = [session.tmProgram(), [session.tmState(TM_RADIUS)]]
  while (session.stepTm()) states.push(session.tmState(TM_RADIUS))
  session.free()
  return { program, states }
}
/** The window a frame sends of a tape holding `cells` with its head at `head`, as `symbolicFrame` takes it. */
const windowAt = (cells: readonly string[], head: number) => {
  const from = Math.max(0, head - TM_RADIUS)
  return [cells.slice(from, head + TM_RADIUS + 1).join(' '), from, head] as const
}
/** Whether `cell` draws its value with an ellipsis, its text wider than the room inside its border and padding. */
const isCut = (cell: HTMLElement) => {
  const value = valueIn(cell)
  const text = document.createRange()
  text.selectNodeContents(value)
  const style = getComputedStyle(value)
  const sides = [style.paddingLeft, style.paddingRight, style.borderLeftWidth, style.borderRightWidth]
  const room = rect(value).width - sides.reduce((sum, side) => sum + Number.parseFloat(side), 0)
  return (
    style.textOverflow === 'ellipsis' &&
    style.overflowX !== 'visible' &&
    text.getBoundingClientRect().width > room + 0.5
  )
}
/** Where the character `at` of a cell's value is drawn, from its end where `at` is negative. */
const character = (cell: HTMLElement, at: number) => {
  const text = valueIn(cell).firstChild as Text
  const range = document.createRange()
  range.setStart(text, at < 0 ? text.length + at : at)
  range.setEnd(text, range.startOffset + 1)
  return range.getBoundingClientRect()
}
/** Where the last character of each value a row shows whole ends, and the top of the value's box. */
const ends = (host: HTMLElement, label: string) =>
  cellsOf(host, label)
    .filter((cell) => valueIn(cell).textContent !== '' && !isCut(cell))
    .map((cell) => ({
      name: nameIn(cell).textContent,
      right: character(cell, -1).right,
      top: rect(valueIn(cell)).top,
    }))
/** The characters of value a cell shows whole, in a view with room for two columns. */
const roomOf = (name: string | null) => (name === 'rr' ? 9 : 4)
/** The tooltip each cell has to have: its value where that is longer than the narrowest cell shows, else none. */
const titlesFor = (cells: readonly HTMLElement[]) =>
  cells.map((cell) => valueIn(cell).textContent ?? '').map((value) => (value.length > 2 ? value : null))
/** Where the baseline of `el`'s first line is, read off an empty box put at its start and taken away. */
const baseline = (el: HTMLElement) => {
  const mark = document.createElement('span')
  mark.style.display = 'inline-block'
  el.prepend(mark)
  const { bottom } = rect(mark)
  mark.remove()
  return bottom
}
/** Runs `check` in each style, whose value fonts are not one, and puts the page's own back. */
const inEachStyle = (check: (style: string) => void) => {
  const root = document.documentElement
  const { style } = root.dataset
  try {
    for (const each of ['instrument', 'paper', 'terminal']) {
      root.dataset.style = each
      check(each)
    }
  } finally {
    if (style === undefined) delete root.dataset.style
    else root.dataset.style = style
  }
}
/** The names of a row's cells whose value has a border a reader sees. */
const outlined = (host: HTMLElement, label = 'regs') =>
  cellsOf(host, label)
    .filter((cell) => getComputedStyle(valueIn(cell)).borderTopColor !== 'rgba(0, 0, 0, 0)')
    .map((cell) => nameIn(cell).textContent)
/** The room between the view's left edge and its text, the status line's. */
const roomAtLeft = (host: HTMLElement) => rect(host.querySelector('.tm-line') as HTMLElement).left - rect(host).left
/** The room between the end of a row's longest line and the view's right edge, to half a pixel. */
const roomAtRight = (host: HTMLElement, label: string) =>
  rect(host).right - Math.max(...cellsOf(host, label).map((cell) => rect(cell).right)) + 0.5
/** Whether `el` stands between the sides of `box`, to half a pixel. */
const inside = (el: HTMLElement, box: HTMLElement) =>
  rect(el).left >= rect(box).left - 0.5 && rect(el).right <= rect(box).right + 0.5
/** And between its top and its bottom too. */
const inSight = (el: HTMLElement, box: HTMLElement) =>
  inside(el, box) && rect(el).top >= rect(box).top - 0.5 && rect(el).bottom <= rect(box).bottom + 0.5
const itemOf = (host: HTMLElement) => host.querySelector<HTMLButtonElement>('.tapes-follow') as HTMLButtonElement
const following = (host: HTMLElement) => itemOf(host).getAttribute('aria-checked') === 'true'

beforeAll(async () => {
  await page.viewport(1000, 700)
})

afterEach(() => {
  for (const el of document.querySelectorAll(`.${FIXTURE}`)) el.remove()
})

describe('a symbolic machine’s tapes in the TM view', () => {
  it('draws every one-cell tape in one row, the counts next to rr', async () => {
    const { host, pane } = mount(SYMBOLIC_SUM)
    await drawn(pane, SUM_FRAMES[3], SUM_FRAMES[2])
    expect(rows(host).map((row) => labelOf(row).textContent)).toEqual(['regs', 'work', 'stack', 'heap', 'box'])
    expect(namesIn(host, 'regs')).toEqual(['rr', 'pairs', 'boxes', 'r0', 'r1'])
    expect(cellsOf(host, 'regs').map((cell) => valueIn(cell).textContent)).toEqual(['3', '0', '0', '1', '2'])
    expect(rowOf(host, 'regs').getAttribute('aria-label')).toBe('registers, 5 cells; this step wrote rr: 3')
    const cells = cellsOf(host, 'regs')
    expect(new Set(cells.map((cell) => rect(valueIn(cell)).top)).size, 'the values stand in one line').toBe(1)
    for (const cell of cells) {
      expect(rect(nameIn(cell)).bottom, 'a name stands above its value').toBeLessThanOrEqual(rect(valueIn(cell)).top)
    }
    inEachStyle((style) => {
      for (const cell of cells)
        expect(inside(nameIn(cell), cell), `${style}: ${cell.textContent} in its cell`).toBe(true)
    })
  })

  it('stands the cells of both rows in columns of one width, rr’s in two of them', async () => {
    const shared = Array.from({ length: 30 }, (_, i) => `r${i + 40}`)
    const own = symbolicProgram(FORTY, [[]], shared)
    const together = symbolicProgram(FORTY.slice(1), [[]], [...shared.slice(0, 10), 'rr', ...shared.slice(10)])
    for (const program of [own, together]) {
      const { host, pane } = mount(program)
      await drawn(pane, symbolicFrame(program, 0))
      inEachStyle((style) => {
        const start = rect(boxOf(host, 'regs')).left
        const column = rect(register(host, 'r0')).width
        if (style === 'instrument') {
          expect(column, 'the first style’s column').toBeGreaterThanOrEqual(42)
          expect(column, 'the first style’s column').toBeLessThanOrEqual(45)
        }
        const lefts = (label: string) => {
          let next = 0
          const at = cellsOf(host, label).map((cell) => {
            const name = nameIn(cell).textContent
            const slot = (rect(cell).left - start) / column
            const wide = name === 'rr' ? 2 : 1
            expect(slot, `${style}: ${name} on a column`).toBeCloseTo(Math.round(slot), 1)
            expect(rect(cell).width, `${style}: ${name}’s width`).toBeCloseTo(wide * column, 1)
            if (Math.round(slot) !== 0) expect(Math.round(slot), `${style}: ${name} next to the one before`).toBe(next)
            next = Math.round(slot) + wide
            return Math.round(slot)
          })
          expect(
            new Set(cellsOf(host, label).map((cell) => rect(cell).top)).size,
            'more lines than one',
          ).toBeGreaterThan(1)
          return new Set(at)
        }
        const columns = lefts('regs')
        if (style === 'instrument') expect(columns.size, 'precondition: one column left before rr on `shared`').toBe(11)
        const others = [...lefts('shared')].filter((slot) => !columns.has(slot))
        expect(others, `${style}: a column of \`shared\` that \`regs\` has not`).toEqual([])
      })
      host.remove()
    }
  })

  it('stands a label on the line of its row’s names, and on that of its values in a row with none', async () => {
    const program = symbolicProgram(
      FORTY,
      [['r1'], ['r38']],
      FORTY.slice(1).map((_, i) => `a${i}`),
    )
    const { host, pane } = mount(program, 320)
    const seen = () => {
      const all: unknown[] = []
      inEachStyle((style) => {
        for (const label of ['regs', 'shared']) {
          const at = baseline(labelOf(rowOf(host, label)))
          const { scrollTop } = boxOf(host, label)
          const name = baseline(nameIn(cellsOf(host, label)[0] as HTMLElement))
          expect(at, `${style}: ${label} on its first names’ line`).toBeCloseTo(name + scrollTop, 0)
          all.push(at)
        }
        const middle = ({ top, bottom }: DOMRect) => (top + bottom) / 2
        for (const label of ['work', 'stack', 'heap', 'box']) {
          const beside = middle(rect(rowOf(host, label).querySelector('.cell') as HTMLElement))
          expect(middle(rect(labelOf(rowOf(host, label)))), `${style}: ${label} beside its value`).toBeCloseTo(
            beside,
            0,
          )
        }
        all.push(rect(rowOf(host, 'work')).top)
      })
      return all
    }
    await drawn(pane, symbolicFrame(program, 1), symbolicFrame(program, 0))
    const first = seen()
    await drawn(pane, symbolicFrame(program, 2), symbolicFrame(program, 1))
    expect(boxOf(host, 'regs').scrollTop, 'precondition: scrolled to r38').toBeGreaterThan(0)
    expect(seen(), 'with the row scrolled').toEqual(first)
    pane.setResult(true, false)
    await drawn(pane, symbolicFrame(program, 2), symbolicFrame(program, 1))
    expect(seen(), 'with the result marked').toEqual(first)
  })

  it.each([1200, 744, 600, 320, 140])('is no wider than a %i px view, and never scrolls sideways', async (width) => {
    await page.viewport(1300, 700)
    onTestFinished(() => page.viewport(1000, 700))
    const program = symbolicProgram(FORTY, [FORTY.slice(0, 1)], ['a0', 'a1', 'a2', 'a3', 'a4', 'a5', 'a6', 'a7'])
    const { host, pane } = mount(program, width)
    const holds = Object.fromEntries(FORTY.map((name) => [name, WIDEST]))
    await drawn(pane, symbolicFrame(program, 0))
    pane.setResult(true, false)
    const shared = Array.from({ length: 8 }, () => WIDEST).join(' ')
    await drawn(pane, symbolicFrame(program, 1, { ...holds, shared }), symbolicFrame(program, 0))
    expect(host.scrollWidth, 'the view is no wider than its box').toBeLessThanOrEqual(host.clientWidth)
    const room = roomAtLeft(host)
    inEachStyle((style) => {
      for (const label of ['regs', 'shared']) {
        const row = boxOf(host, label)
        expect(rect(row).right, `${style}: ${label} in the view`).toBeLessThanOrEqual(rect(host).right + 0.5)
        expect(row.scrollWidth, `${style}: ${label} has nothing past its side`).toBeLessThanOrEqual(row.clientWidth)
        if (width >= 320)
          expect(roomAtRight(host, label), `${style}: ${label} clear of the view’s edge`).toBeGreaterThanOrEqual(room)
        const out = cellsOf(host, label).filter((cell) => !inside(cell, row) || !inside(valueIn(cell), row))
        expect(
          out.map((cell) => nameIn(cell).textContent),
          `${style}: ${label}’s cells past its sides`,
        ).toEqual([])
      }
    })
  })

  it('ends its lines as far from the view’s edge as the view’s text starts, at every width', async () => {
    const program = symbolicProgram(
      FORTY,
      [[]],
      FORTY.map((_, i) => `a${i}`),
    )
    const { host, pane } = mount(program)
    await drawn(pane, symbolicFrame(program, 0))
    const room = roomAtLeft(host)
    expect(room, 'precondition: the status line’s').toBe(8)
    const seen = new Set<number>()
    for (let width = 700; width < 750; width++) {
      host.style.width = `${width}px`
      for (const label of ['regs', 'shared']) {
        expect(roomAtRight(host, label), `${label} at ${width} px`).toBeGreaterThanOrEqual(room)
      }
      seen.add(new Set(cellsOf(host, 'shared').map((cell) => rect(cell).left)).size)
    }
    expect(seen.size, 'precondition: a column more on the way').toBeGreaterThan(1)
  })

  it('leaves room between neighbours that are full', async () => {
    const { host, pane } = mount(SYMBOLIC_SUM)
    for (const value of ['999', '-999']) {
      const names = ['pairs', 'boxes', 'r0', 'r1']
      await drawn(pane, symbolicFrame(SYMBOLIC_SUM, 0, Object.fromEntries(names.map((name) => [name, value]))))
      inEachStyle((style) => {
        const cells = names.map((name) => register(host, name))
        for (const [i, cell] of cells.slice(1).entries()) {
          const before = cells[i] as HTMLElement
          const values = character(cell, 0).left - character(before, -1).right
          expect(values, `${style}: ${value} beside ${value}`).toBeGreaterThanOrEqual(6)
          const said = rect(nameIn(cell)).left - rect(nameIn(before)).right
          expect(said, `${style}: ${nameIn(cell).textContent} beside the name before`).toBeGreaterThanOrEqual(6)
        }
      })
    }
  })

  it('outlines the written cell and moves nothing below the row', async () => {
    const { host, pane } = mount(SYMBOLIC_SUM)
    const seen = () => ({ top: rect(rowOf(host, 'work')).top, r0: rect(valueIn(register(host, 'r0'))).width })
    await drawn(pane, SUM_FRAMES[1], SUM_FRAMES[0])
    expect(outlined(host), 'after pc0').toEqual(['r0'])
    const first = seen()
    await drawn(pane, SUM_FRAMES[2], SUM_FRAMES[1])
    expect(outlined(host), 'after pc1').toEqual(['r1'])
    expect(seen(), 'the work row and r0, no longer outlined').toEqual(first)
  })

  it('keeps each register and its last digit where they are over the whole of sum-to.rxt', async () => {
    const { program, states } = await sumTo()
    const { host, pane } = mount(program)
    const seen = () => ({
      cells: places(host, 'regs'),
      ends: ends(host, 'regs'),
      below: rect(rowOf(host, 'work')).top,
    })
    let first: ReturnType<typeof seen> | null = null
    const values = new Set<string>()
    for (const [step, state] of states.entries()) {
      pane.setResult(step === states.length - 1, false)
      pane.render(state, controlState(true, 'step 9 of 9'), states[step - 1] ?? null)
      const now = seen()
      first ??= now
      expect(now, `at step ${step}`).toEqual(first)
      for (const cell of cellsOf(host, 'regs')) values.add(valueIn(cell).textContent ?? '')
    }
    expect(states.length, 'precondition: a run').toBeGreaterThan(100)
    expect(new Set([...values].map((value) => value.length)), 'precondition: of one digit and of two').toEqual(
      new Set([1, 2]),
    )
    expect(host.querySelector('.result-word'), 'precondition: the result marked at its end').not.toBeNull()
    expect(new Set(first?.cells.map(({ top }) => top)).size, 'precondition: lines').toBe(2)
  })

  it.each([600, 320])('keeps each register where it is whatever they hold, in a %i px view', async (width) => {
    const { host, pane } = mount(SYMBOLIC_SUM, width)
    await drawn(pane, SUM_FRAMES[0])
    const seen = () => ({ cells: places(host, 'regs'), below: rect(rowOf(host, 'work')).top })
    const first = seen()
    const last = ends(host, 'regs')
    expect(first.cells.map(({ name }) => name)).toEqual(['rr', 'pairs', 'boxes', 'r0', 'r1'])
    for (const cell of cellsOf(host, 'regs')) {
      const name = nameIn(cell)
      expect(rect(name).right, `${name.textContent} ends where its value’s cell does`).toBeCloseTo(
        rect(valueIn(cell)).right,
        1,
      )
      expect(rect(cell).right - rect(name).right, 'at its column’s right edge').toBeLessThanOrEqual(2)
    }
    for (const [i, value] of HELD.entries()) {
      const holds = Object.fromEntries(['rr', 'r0', 'r1', 'pairs', 'boxes'].map((name) => [name, value]))
      const wrote = i % 3
      await drawn(pane, symbolicFrame(SYMBOLIC_SUM, wrote + 1, holds), SUM_FRAMES[wrote])
      expect(outlined(host), 'precondition: a cell outlined').toEqual([['r0', 'r1', 'rr'][wrote]])
      expect(seen(), `holding "${value}"`).toEqual(first)
      const whole = last.filter(({ name }) => value !== '' && value.length <= roomOf(name))
      expect(ends(host, 'regs'), `where "${value}" ends`).toEqual(whole)
    }
    pane.setResult(true, false)
    for (const value of ['3', '479001600']) {
      await drawn(pane, symbolicFrame(SYMBOLIC_SUM, 4, { rr: value }), SUM_FRAMES[3])
      expect(host.querySelectorAll('.tm-result').length, 'precondition: the result marked').toBe(1)
      expect(seen(), `with ${value} marked as the result`).toEqual(first)
      expect(ends(host, 'regs'), `where ${value} ends, marked as the result`).toEqual(last)
    }
  })

  it('keeps each register of a shared tape where it is too', async () => {
    const shared = ['r1', 'r2', 'rr', 'r4', 'r5']
    const program = symbolicProgram(['r0'], [[]], shared)
    const { host, pane } = mount(program)
    await drawn(pane, symbolicFrame(program, 0))
    const seen = () => ({ cells: places(host, 'shared'), below: rect(rowOf(host, 'work')).top })
    const first = seen()
    const last = ends(host, 'shared')
    expect(first.cells.map(({ name }) => name)).toEqual(shared)
    for (const [i, value] of HELD.filter((value) => value !== '').entries()) {
      const window = shared.map(() => value).join(' ')
      await drawn(pane, symbolicFrame(program, 0, { shared: [window, 0, i % shared.length] }))
      expect(outlined(host, 'shared'), 'precondition: the head has moved').toEqual([shared[i % shared.length]])
      expect(seen(), `holding "${value}"`).toEqual(first)
      const whole = last.filter(({ name }) => value.length <= roomOf(name))
      expect(ends(host, 'shared'), `where "${value}" ends`).toEqual(whole)
    }
    pane.setResult(true, false)
    await drawn(pane, symbolicFrame(program, 1, { shared: ['0 0 479001600 0 0', 0, 2] }))
    expect(host.querySelectorAll('.tm-result').length, 'precondition: the result marked').toBe(1)
    expect(seen(), 'with the result marked').toEqual(first)
    expect(ends(host, 'shared'), 'the digits, with the result marked').toEqual(last)
  })

  it('keeps every register of a shared tape longer than a frame’s window where it is, as the head crosses it', async () => {
    const shared = Array.from({ length: 60 }, (_, i) => `r${i + 1}`)
    const program = symbolicProgram(['rr'], [[]], shared)
    const { host, pane } = mount(program, 744)
    const cells = shared.map((_, i) => `${i + 100}`)
    const at = (head: number) => symbolicFrame(program, 0, { shared: windowAt(cells, head) })
    await drawn(pane, at(0))
    const seen = () => ({ cells: places(host, 'shared'), below: rect(rowOf(host, 'work')).top })
    const first = seen()
    for (const head of [0, 1, 30, 59, 45, 8]) {
      await drawn(pane, at(head))
      expect(namesIn(host, 'shared'), `the head at ${head}`).toEqual(shared)
      expect(seen(), `the head at ${head}`).toEqual(first)
      expect(outlined(host, 'shared')).toEqual([shared[head]])
      const values = cellsOf(host, 'shared').map((cell) => valueIn(cell).textContent)
      expect(values, `values, the head at ${head}`).toEqual(
        cells.map((value, i) => (Math.abs(i - head) <= TM_RADIUS ? value : '')),
      )
    }
    expect(boxOf(host, 'shared').scrollTop, 'precondition: with no scroll').toBe(0)
  })

  it('cuts a value longer than its cell, whose tooltip is the whole of it', async () => {
    const program = symbolicProgram(['r0', 'rr'], [['r0', 'rr', 'pairs']], ['r1', 'a0'])
    const { host, pane } = mount(program)
    const cells = () => [...cellsOf(host, 'regs'), ...cellsOf(host, 'shared')]
    /** Draws each cell holding a number as long as `digits` says of its name, `sign` and all. */
    const held = async (digits: (name: string) => number, sign = '') => {
      const of = (name: string) => sign + '9'.repeat(digits(name) - sign.length)
      const holds = { r0: of('r0'), rr: of('rr'), pairs: of('pairs'), boxes: of('boxes') }
      const frame = symbolicFrame(program, 1, { ...holds, shared: `${of('r1')} ${of('a0')}` })
      await drawn(pane, frame, symbolicFrame(program, 0))
    }
    const whole = () => {
      inEachStyle((style) => {
        for (const cell of cells()) expect(isCut(cell), `${style}: ${cell.textContent} cut`).toBe(false)
      })
      expect(cells().map((cell) => cell.getAttribute('title'))).toEqual(titlesFor(cells()))
    }
    await held((name) => (name === 'rr' ? 9 : 3))
    whole()
    await held(roomOf)
    whole()
    await held(roomOf, '-')
    whole()
    for (const digits of [(name: string) => roomOf(name) + 1, () => 20]) {
      await held(digits)
      inEachStyle((style) => {
        for (const cell of cells()) {
          expect(isCut(cell), `${style}: ${cell.textContent} cut`).toBe(true)
          expect(character(cell, 0).left, `${style}: ${cell.textContent} cut at its end`).toBeGreaterThan(
            rect(cell).left,
          )
        }
      })
      expect(cells().map((cell) => cell.title)).toEqual(cells().map((cell) => valueIn(cell).textContent))
      expect(cells().map((cell) => cell.title.length)).toEqual(
        cells().map((cell) => digits(nameIn(cell).textContent ?? '')),
      )
    }
    const all = '9'.repeat(20)
    expect(rowOf(host, 'regs').getAttribute('aria-label'), 'said whole').toBe(
      `registers, 4 cells; this step wrote rr: ${all}, pairs: ${all}, r0: ${all}`,
    )
    expect(rowOf(host, 'shared').getAttribute('aria-label')).toBe(`tape shared, head at r1, reading ${all}`)
    await held(() => 1)
    whole()
  })

  it.each([154, 140, 120])('has the whole of every value it cuts as a tooltip, in a %i px view', async (width) => {
    const own = symbolicProgram(['rr', 'r0', 'r1153'], [[]], ['r1', 'a0'])
    const together = symbolicProgram(['r0', 'r1153'], [[]], ['r1', 'rr', 'a0'])
    const cutAt = new Set<number>()
    for (const program of [own, together]) {
      const { host, pane } = mount(program, width)
      pane.setResult(true, false)
      const cells = () => [...cellsOf(host, 'regs'), ...cellsOf(host, 'shared')]
      for (const value of ['99', '9999', '-999', '99999', '99999999', '999999999']) {
        const holds = Object.fromEntries(tapeNamesOf(program).map((name) => [name, value]))
        const shared = (program.symbolic?.find(({ kind }) => kind === 'shared')?.registers ?? []).map(() => value)
        await drawn(pane, symbolicFrame(program, 1, { ...holds, shared: shared.join(' ') }))
        expect(cells().map((cell) => cell.getAttribute('title'))).toEqual(titlesFor(cells()))
        inEachStyle((style) => {
          for (const cell of cells()) {
            const at = `${style}: ${nameIn(cell).textContent} holding ${value}`
            if (isCut(cell)) expect(cell.title, `${at}, cut`).toBe(value)
            // The first style's fonts are the page's own. The machine's decide in the others whether 154 px has room.
            if (style === 'instrument' && isCut(cell) && nameIn(cell).textContent === 'rr') cutAt.add(value.length)
            expect(inside(nameIn(cell), cell), `${at}: its name in its cell`).toBe(true)
          }
        })
      }
      host.remove()
    }
    expect(cutAt.has(9), 'an answer cut in the first style').toBe(width < 154)
  })

  it.each([154, 140, 120])('draws `result` whole or not at all, in a %i px view', async (width) => {
    const shared = symbolicProgram(['r0'], [[]], ['r1', 'rr', 'r2'])
    for (const [program, label] of [
      [SYMBOLIC_SUM, 'regs'],
      [shared, 'shared'],
    ] as const) {
      const { host, pane } = mount(program, width)
      const frame = symbolicFrame(program, program.states.length - 1)
      await drawn(pane, frame)
      const seen = () => {
        const all: unknown[] = []
        inEachStyle(() => {
          const names = cellsOf(host, label).map((cell) => rect(nameIn(cell)).left)
          all.push(places(host, label), names, ends(host, label), rect(rowOf(host, 'work')).top)
        })
        return all
      }
      const first = seen()
      pane.setResult(true, false)
      await drawn(pane, frame)
      expect(seen(), `${label}, with the result marked`).toEqual(first)
      const word = host.querySelector('.result-word') as HTMLElement
      const [cell, line] = [word.closest('.reg') as HTMLElement, word.parentElement as HTMLElement]
      expect(cell.textContent, 'in the text a screen reader is given').toBe('rrresult0')
      inEachStyle((style) => {
        const at = `${label}, ${style}`
        expect(getComputedStyle(word).visibility, `${at}: kept for a screen reader`).toBe('visible')
        expect(rect(word).width, `${at}: kept for a screen reader`).toBeGreaterThan(0)
        if (rect(word).top < rect(line).bottom) {
          expect(rect(word).left, `${at}: clear of the cell’s edge`).toBeGreaterThanOrEqual(rect(cell).left)
        } else expect(getComputedStyle(line).overflowY, `${at}: out of the line, and cut off there`).toBe('clip')
        expect(rect(line).left, `${at}: the name’s line in its cell`).toBeGreaterThanOrEqual(rect(cell).left - 0.5)
      })
      host.remove()
    }
  })

  it('says `result` inside rr’s cell, beside its name and above its value', async () => {
    const shared = symbolicProgram(['r0'], [[]], ['r1', 'rr', 'r2'])
    for (const [program, label] of [
      [SYMBOLIC_SUM, 'regs'],
      [shared, 'shared'],
    ] as const) {
      const { host, pane } = mount(program)
      const held = label === 'regs' ? { rr: '479001600' } : { shared: '7 479001600 7' }
      const last = program.states.length - 1
      const rr = () => cellsOf(host, label).find((cell) => nameIn(cell).textContent === 'rr') as HTMLElement
      await drawn(pane, symbolicFrame(program, last, held))
      expect(host.querySelector('.result-word'), 'before the result').toBeNull()
      pane.setResult(true, false)
      await drawn(pane, symbolicFrame(program, last, held))
      const said = [...host.querySelectorAll<HTMLElement>('.result-word')]
      expect(said.map((el) => el.textContent)).toEqual(['result'])
      expect(rr().closest('.tm-result'), 'the tint round the cell').not.toBeNull()
      inEachStyle((style) => {
        const word = rect(said[0] as HTMLElement)
        const [name, value, cell] = [rect(nameIn(rr())), rect(valueIn(rr())), rect(rr())]
        const at = `${label}, ${style}`
        expect(word.right, `${at}: clear of the name`).toBeLessThanOrEqual(name.left - 2)
        expect(word.left, `${at}: clear of the cell’s edge`).toBeGreaterThanOrEqual(cell.left + 2)
        expect(word.top, `${at}: in the cell`).toBeGreaterThanOrEqual(cell.top)
        expect(word.bottom, `${at}: above the value`).toBeLessThanOrEqual(value.top + 0.5)
        expect(word.top, `${at}: on the name’s line`).toBeLessThan(name.bottom)
        expect(isCut(rr()), `${at}: nine digits cut`).toBe(false)
        const tops = cellsOf(host, label).map((each) => rect(valueIn(each)).top)
        expect(new Set(tops).size, `${at}: the values in one line`).toBe(1)
      })
      pane.setResult(false, false)
      await drawn(pane, symbolicFrame(program, last, held))
      expect(host.querySelector('.result-word'), 'and gone with the result').toBeNull()
    }
  })

  it('leaves rr’s mark to its word in forced colours', async (ctx) => {
    chromiumOnly(ctx, 'forced colours are CDP’s Emulation.setEmulatedMedia, which only Chromium has')
    const { host, pane } = mount(SYMBOLIC_SUM)
    pane.setResult(true, false)
    await drawn(pane, symbolicFrame(SYMBOLIC_SUM, 4, { heap: '52 0 41 1' }, { result: [{ from: 2, to: 4 }] }))
    await cdp().send('Emulation.setEmulatedMedia', { features: [{ name: 'forced-colors', value: 'active' }] })
    onTestFinished(async () => {
      await cdp().send('Emulation.setEmulatedMedia', { features: [] })
    })
    const outline = (label: string) =>
      getComputedStyle(boxOf(host, label).querySelector('.tm-result') as HTMLElement).outlineStyle
    expect(outline('heap'), 'precondition: a box with no word').toBe('solid')
    expect(outline('regs')).toBe('none')
  })

  it('brings a 20-digit result back in sight in a 320px view', async () => {
    const program = symbolicProgram(FORTY, [['r38'], []])
    const { host, pane } = mount(program, 320)
    const wrote = symbolicFrame(program, 1, { rr: WIDEST })
    await drawn(pane, wrote, symbolicFrame(program, 0))
    const row = boxOf(host, 'regs')
    expect(row.scrollTop, 'precondition: the row stands at r38, which the step wrote').toBeGreaterThan(0)
    pane.setResult(true, false)
    await drawn(pane, symbolicFrame(program, 2, { rr: WIDEST }), wrote)
    const marked = [...row.querySelectorAll<HTMLElement>('.tm-result')]
    expect(marked.map((el) => el.textContent)).toEqual([`rrresult${WIDEST}`])
    expect(rect(marked[0] as HTMLElement).width, 'the tint over the whole cell').toBe(rect(register(host, 'rr')).width)
    expect(inSight(register(host, 'rr'), row), 'rr in sight').toBe(true)
  })

  it('outlines nothing with no frame before', async () => {
    const { host, pane } = mount(SYMBOLIC_SUM)
    await drawn(pane, SUM_FRAMES[2], SUM_FRAMES[1])
    expect(outlined(host), 'precondition: an outline where there is one').toEqual(['r1'])
    await drawn(pane, SUM_FRAMES[2], null)
    expect(outlined(host)).toEqual([])
    expect(rowOf(host, 'regs').getAttribute('aria-label'), 'and says of none that it was not written').toBe(
      'registers, 5 cells',
    )
  })

  it('is at most 5 lines high, and scrolls only when the written cell is out of sight', async () => {
    const program = symbolicProgram(FORTY, [['r1'], ['r17'], ['r38'], ['r37'], [], ['pairs'], ['pairs', 'r38']])
    const at = (step: number) => symbolicFrame(program, step)
    const { host, pane } = mount(program, 320)
    const row = () => boxOf(host, 'regs')
    await drawn(pane, at(1), at(0))
    expect(outlined(host)).toEqual(['r1'])
    expect(row().scrollTop, 'r1 in sight').toBe(0)
    const lines = [...new Set(cellsOf(host, 'regs').map((cell) => rect(cell).top))]
    expect(lines.length, 'precondition: more lines than it shows').toBe(9)
    const shown = cellsOf(host, 'regs')
      .filter((cell) => inSight(cell, row()))
      .map((cell) => rect(cell).top)
    expect(new Set(shown).size, 'the lines in sight').toBe(5)
    expect(rect(row()).height, 'and no more of the next').toBeLessThan((lines[5] ?? 0) - (lines[0] ?? 0))
    await drawn(pane, at(2), at(1))
    const middle = rect(row()).top + rect(row()).height / 2
    expect(rect(register(host, 'r17')).top, 'precondition: r17 in sight, under the middle').toBeGreaterThan(middle)
    expect(row().scrollTop, 'and the row not centred on it').toBe(0)
    await drawn(pane, at(3), at(2))
    expect(outlined(host)).toEqual(['r38'])
    const top = row().scrollTop
    expect(top, 'moved to r38').toBeGreaterThan(0)
    expect(inSight(register(host, 'r38'), row()), 'r38 in sight').toBe(true)
    expect(rect(row()).bottom - rect(register(host, 'r38')).bottom, 'by the smallest move').toBeLessThanOrEqual(1)
    await drawn(pane, at(4), at(3))
    expect(row().scrollTop, 'r37, already in sight').toBe(top)
    await drawn(pane, at(5), at(4))
    expect(row().scrollTop, 'a step that wrote no register').toBe(top)
    await drawn(pane, at(6), at(5))
    expect(outlined(host)).toEqual(['pairs'])
    expect(inSight(register(host, 'pairs'), row()), 'a count written alone').toBe(true)
    await drawn(pane, at(7), at(6))
    expect(outlined(host)).toEqual(['pairs', 'r38'])
    expect(inSight(register(host, 'r38'), row()), 'of a register and a count, the register').toBe(true)
    expect(inSight(register(host, 'pairs'), row()), 'precondition: no room for both').toBe(false)
    expect(following(host), 'its own scrolls are not the user’s').toBe(true)
  })

  it('keeps the head of a shared tape past 5 lines in sight by the smallest move', async () => {
    const shared = Array.from({ length: 60 }, (_, i) => `r${i + 1}`)
    const program = symbolicProgram(['rr'], [[]], shared)
    const { host, pane } = mount(program, 320)
    const row = () => boxOf(host, 'shared')
    const cell = (i: number) => cellsOf(host, 'shared')[i] as HTMLElement
    const zeros = shared.map(() => '0')
    const at = (head: number) => drawn(pane, symbolicFrame(program, 0, { shared: windowAt(zeros, head) }))
    await at(22)
    expect(row().scrollTop, 'the head on the fifth line').toBe(0)
    await at(59)
    expect(row().scrollTop, 'moved to the last').toBeGreaterThan(0)
    expect(inSight(cell(59), row())).toBe(true)
    await at(20)
    expect(inSight(cell(20), row()), 'and back').toBe(true)
    expect(rect(cell(20)).top - rect(row()).top, 'no further than its own line').toBeLessThanOrEqual(1)
    expect(following(host)).toBe(true)
  })

  it('stops following when the row is scrolled by hand, and follows again from the menu', async () => {
    const program = symbolicProgram(FORTY, [['r1'], ['r38']])
    const at = (step: number) => symbolicFrame(program, step)
    const { host, pane } = mount(program, 320)
    const row = () => boxOf(host, 'regs')
    await drawn(pane, at(1), at(0))
    row().scrollTop = 60
    await frames()
    expect(following(host), 'once the row was scrolled by hand').toBe(false)
    await drawn(pane, at(2), at(1))
    expect(row().scrollTop, 'r38 written, the row left where it was').toBe(60)
    expect(inSight(register(host, 'r38'), row()), 'precondition: r38 out of sight').toBe(false)
    await userEvent.click(host.querySelector('.view-more') as HTMLElement)
    await userEvent.click(itemOf(host))
    await frames()
    expect(following(host)).toBe(true)
    expect(inSight(register(host, 'r38'), row()), 'r38 in sight, with no step drawn').toBe(true)
  })

  it('keeps following when a wider view leaves the row nothing to scroll', async () => {
    const program = symbolicProgram(FORTY, [['r38']])
    const { host, pane } = mount(program, 320)
    await drawn(pane, symbolicFrame(program, 1), symbolicFrame(program, 0))
    const row = boxOf(host, 'regs')
    expect(row.scrollTop, 'precondition: scrolled to r38').toBeGreaterThan(0)
    host.style.width = '600px'
    await frames()
    expect({ top: row.scrollTop, following: following(host) }).toEqual({ top: 0, following: true })
    host.style.width = '320px'
    await frames()
    expect(inSight(register(host, 'r38'), row), 'and r38 in sight in a narrower one').toBe(true)
  })

  it('keeps following when a rebuilt layout puts its scroll back', async () => {
    const program = symbolicProgram(FORTY, [['r38']])
    const { host, pane } = mount(program, 320)
    await drawn(pane, symbolicFrame(program, 1), symbolicFrame(program, 0))
    const row = boxOf(host, 'regs')
    const was = row.scrollTop
    expect(was, 'precondition: scrolled to r38').toBeGreaterThan(0)
    host.remove()
    document.body.append(host)
    expect(row.scrollTop, 'precondition: a row put back stands at its start').toBe(0)
    restoreScroll(row, was, 0)
    await frames()
    expect({ top: row.scrollTop, following: following(host) }).toEqual({ top: was, following: true })
  })

  it('draws a shared tape with its registers’ names and its head', async () => {
    const shared = ['r1', 'r2', 'r3', 'rr', 'r5', 'r6', 'a0']
    const program = symbolicProgram(['r0'], [[]], shared)
    const { host, pane } = mount(program)
    pane.setResult(true, false)
    await drawn(pane, symbolicFrame(program, 1, { shared: ['30 4000 5 6 7', 2, 4] }))
    expect(
      rows(host)
        .map((row) => labelOf(row).textContent)
        .slice(0, 3),
    ).toEqual(['regs', 'shared', 'work'])
    expect(namesIn(host, 'shared')).toEqual(shared)
    expect(cellsOf(host, 'shared').map((cell) => valueIn(cell).textContent)).toEqual([
      '',
      '',
      '30',
      '4000',
      '5',
      '6',
      '7',
    ])
    expect(outlined(host, 'shared'), 'the head, on cell 4').toEqual(['r5'])
    for (const cell of cellsOf(host, 'shared')) {
      expect(rect(nameIn(cell)).bottom, 'a name stands above its value').toBeLessThanOrEqual(rect(valueIn(cell)).top)
    }
    const marked = [...host.querySelectorAll('.tm-result')].map((el) => el.textContent)
    expect(marked, 'the result, on the tape rr is on').toEqual(['rrresult4000'])
  })

  it('fits its longest label in each style', async () => {
    const program = symbolicProgram(['r0'], [[]], ['r1', 'rr'])
    const { host, pane } = mount(program)
    await drawn(pane, symbolicFrame(program, 0))
    inEachStyle((style) => {
      const label = labelOf(rowOf(host, 'shared'))
      expect(label.scrollWidth, `${style}: \`shared\` in its column`).toBeLessThanOrEqual(label.clientWidth)
    })
  })

  it('marks the cells a list result reaches on the heap row', async () => {
    const { host, pane } = mount(SYMBOLIC_SUM)
    pane.setResult(true, false)
    await drawn(pane, symbolicFrame(SYMBOLIC_SUM, 4, { heap: '52 0 41 1' }, { result: [{ from: 2, to: 4 }] }))
    expect([...boxOf(host, 'heap').querySelectorAll('.tm-result')].map((el) => el.children.length)).toEqual([2])
    expect(boxOf(host, 'heap').querySelector('.tm-result')?.textContent).toBe('411')
    expect(rowOf(host, 'heap').getAttribute('aria-description')).toBe('the result’s cells marked')
  })

  it('leaves nothing of itself on a character machine drawn after it', async () => {
    const { host, pane } = mount(SYMBOLIC_SUM)
    await drawn(pane, SUM_FRAMES[2], SUM_FRAMES[1])
    pane.setProgram(ONE_RULE_PROGRAM, ['REG'])
    await drawn(pane, tmStateOf(0, 0, 'ab'))
    expect(rows(host).map((row) => labelOf(row).textContent)).toEqual(['REG'])
    const [a, b] = [...host.querySelectorAll<HTMLElement>('.tapes .cell')]
    expect(rect(b as HTMLElement).left, 'its cells side by side').toBe(rect(a as HTMLElement).right)
    const fresh = mountTmFixture(ONE_RULE_PROGRAM, ['REG'], { width: 600, height: 500 })
    fresh.host.classList.add(FIXTURE)
    await drawn(fresh.pane, tmStateOf(0, 0, 'ab'))
    const widths = (of: HTMLElement) =>
      [labelOf(rowOf(of, 'REG')), ...of.querySelectorAll<HTMLElement>('.cell')].map((el) => rect(el).width)
    expect(widths(host), 'its label and cells as wide as with no symbolic machine before').toEqual(widths(fresh.host))
  })

  it('leaves a character machine drawn after it REG’s result and a centred head', async () => {
    const shared = symbolicProgram(['r0'], [[]], ['r1', 'rr'])
    const { host, pane } = mount(shared, 300)
    pane.setResult(true, false)
    await drawn(pane, symbolicFrame(shared, 1))
    expect(host.querySelectorAll('.tm-result').length, 'precondition: rr marked, on tape 1').toBe(1)
    pane.setProgram({ ...ONE_RULE_PROGRAM, tapes: 2 }, ['REG', 'WORK'])
    const window = ['#1111#1010#', '01'.repeat(40)]
    await drawn(pane, tmStateOf(0, 0, '', { heads: [0, 40], window_start: [0, 0], window }))
    const marked = [...host.querySelectorAll<HTMLElement>('.tm-result')]
    expect(marked.map((el) => [el.textContent, el.nextElementSibling?.textContent])).toEqual([['1111', 'result']])
    expect(rowOf(host, 'REG').contains(marked[0] as HTMLElement), 'the mark on REG').toBe(true)
    const [work, head] = [boxOf(host, 'WORK'), rowOf(host, 'WORK').querySelector('.cell.head') as HTMLElement]
    expect(work.scrollWidth - work.clientWidth, 'precondition: WORK overflows its row').toBeGreaterThan(100)
    const middle = (el: HTMLElement) => rect(el).left + rect(el).width / 2
    expect(Math.abs(middle(head) - middle(work)), 'WORK’s head off its row’s middle').toBeLessThanOrEqual(1)
  })

  it('shows no width in the status line', async () => {
    const { host, pane } = mount(SYMBOLIC_SUM)
    await drawn(pane, SUM_FRAMES[2], SUM_FRAMES[1])
    expect(host.querySelector('.tm-status')?.textContent).toBe('step 2 of 9 · pc2')
  })
})
