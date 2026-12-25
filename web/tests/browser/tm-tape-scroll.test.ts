import { afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { TM_RADIUS } from '../../src/protocol'
import { type TapeRow, tapeLabel, tapeRows } from '../../src/tape'
import type { TmProgram, TmState } from '../../src/types'
import { controlState, frames } from './harness'
import { mountTmFixture } from './tm-fixture'

/**
 * **A TAPE ROW SCROLLED SIDEWAYS STAYS WHERE IT WAS SCROLLED ACROSS A STEP**: each row's `.cells` is the box that
 * scrolls (`style.css`), and a box built anew starts at its first cell and draws its scroll bar again. In a TM view
 * 300 px wide, built by hand, a tape whose window is a whole `TM_RADIUS` each side of the head overflows its row:
 * scrolled 40 px by hand, which stops the rows following their heads (`tm-tape-follow.test.ts`), it keeps the same
 * box and the same 40 px at the next step, with that step's cells in it, its label, and nothing left over from the
 * step before.
 *
 * **THE HEAD STAYS PUT ON THE SCREEN, WHICH IS WHY THE SCROLL IS WORTH KEEPING**: once the head is `TM_RADIUS` cells
 * from the tape's start, its index in the window is `TM_RADIUS` at every step, and the window moves under it.
 */

/** The class of the views built by hand, which each case removes. */
const FIXTURE = 'tm-tape-scroll-fixture'
const NAMES = ['REG', 'WORK', 'STACK', 'HEAP', 'BOX']
/** The tape whose window fills a whole radius each side of the head: STACK, a tape that carries no result. */
const LONG = 2
/** STACK's whole tape, longer than any window of it this file draws. */
const STACK = '#0110#1011#0001#1110#0111'.repeat(5)
/** A machine of one accept state on five tapes, for frames built by hand. */
const MACHINE: TmProgram = {
  states: [{ name: 'done', accept: true, rules: [], instr: null }],
  alphabet: ['_', '#', '0', '1', '@'],
  tapes: 5,
  width: 4,
  start: 0,
  listing: [],
  labels: [],
  symbolic: null,
}

/**
 * The frame at `step`: STACK's head at cell `TM_RADIUS + step`, so its window is the `2 * TM_RADIUS + 1` cells from
 * `step` and the head is at its index `TM_RADIUS`, as the core cuts it; every other tape a blank under its head.
 */
const frameAt = (step: number): TmState => ({
  state: 0,
  step,
  heads: NAMES.map((_, i) => (i === LONG ? TM_RADIUS + step : 0)),
  window_start: NAMES.map((_, i) => (i === LONG ? step : 0)),
  window: NAMES.map((_, i) => (i === LONG ? STACK.slice(step, step + 2 * TM_RADIUS + 1) : '_')),
  source_node: null,
  rule: null,
  result: null,
})

const mount = () => {
  const fixture = mountTmFixture(MACHINE, NAMES, { width: 300, height: 400 })
  fixture.host.classList.add(FIXTURE)
  return fixture
}
const rows = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('.tapes > .tape')]
const scrollerOf = (row: HTMLElement) => row.querySelector<HTMLElement>(':scope > .cells') as HTMLElement
const following = (host: HTMLElement) => host.querySelector('.tapes-follow')?.getAttribute('aria-checked') === 'true'
const textOf = (row: HTMLElement) => [...row.querySelectorAll('.cell')].map((c) => c.textContent).join('')
const stepText = (step: number) => controlState(step > 0, `step ${step} of 9`)

/**
 * STACK's row scrolled 40 px as the user scrolls it, with no word to the view first, the case's premise held: the row
 * overflows by more than that, keeps it, and no longer follows its head, which stands further along it.
 *
 * **A FRAME FIRST**, as `tm-tape-follow.test.ts`'s `drawn` waits one: rows a draw built are first measured by their
 * resize observer at the next rendering update, and a write landing in that update after its scroll steps reaches the
 * observer before its own `scroll` event, so it reads as a clamp and following puts the row back.
 */
const scrolled = async (host: HTMLElement): Promise<HTMLElement> => {
  await frames()
  const cells = scrollerOf(rows(host)[LONG] as HTMLElement)
  expect(
    cells.scrollWidth - cells.clientWidth,
    'precondition: STACK’s row overflows by more than 40 px',
  ).toBeGreaterThan(40)
  expect(cells.scrollLeft, 'precondition: STACK’s row follows its head, well past 40 px').toBeGreaterThan(100)
  cells.scrollLeft = 40
  await frames()
  expect(
    { left: cells.scrollLeft, following: following(host) },
    'precondition: STACK’s row holds its scroll, and the rows no longer follow',
  ).toEqual({ left: 40, following: false })
  return cells
}

beforeAll(async () => {
  await page.viewport(1000, 700)
})

afterEach(() => {
  for (const el of document.querySelectorAll(`.${FIXTURE}`)) el.remove()
})

describe('a TM view’s tape rows across a step', () => {
  it('keep the box that scrolls, where it was scrolled to, with the next step’s cells in it', async () => {
    const { host, pane } = mount()
    pane.render(frameAt(0), stepText(0))
    const cells = await scrolled(host)
    pane.render(frameAt(1), stepText(1))
    await frames()
    const row = rows(host)[LONG] as HTMLElement
    expect(
      { same: scrollerOf(row) === cells, left: scrollerOf(row).scrollLeft },
      'STACK’s row’s box that scrolls, and where it is, after one step',
    ).toEqual({ same: true, left: 40 })
    expect(textOf(row), 'STACK’s cells at the step').toBe(frameAt(1).window[LONG])
    expect(row.getAttribute('aria-label'), 'what STACK’s row says at the step').toBe(
      tapeLabel(tapeRows(frameAt(1), NAMES)[LONG] as TapeRow),
    )
    expect(row.querySelectorAll('.cell.head'), 'one head on STACK’s row').toHaveLength(1)
    expect(row.querySelectorAll('.cell')[TM_RADIUS]?.classList.contains('head'), 'the head’s cell').toBe(true)
  })

  /**
   * **THE CELLS ARE KEPT TOO, AND BROUGHT TO EACH FRAME IN PLACE** (the user's choice): a cell whose symbol changes is
   * the same span with the new symbol.
   */
  it('keep their cells, each with the next step’s symbol', async () => {
    const { host, pane } = mount()
    pane.render(frameAt(0), stepText(0))
    const before = [...(rows(host)[LONG] as HTMLElement).querySelectorAll('.cell')]
    pane.render(frameAt(1), stepText(1))
    const after = [...(rows(host)[LONG] as HTMLElement).querySelectorAll('.cell')]
    expect(
      { count: after.length, same: after.every((c, i) => c === before[i]) },
      'STACK’s cells after one step, as many and the same spans',
    ).toEqual({ count: before.length, same: true })
  })

  /**
   * **A KEPT ROW CARRIES NOTHING OF THE STEP BEFORE**: at a halt with a list result, REG's field 0 is boxed with the
   * word `result` after it, HEAP's cells are boxed and HEAP says so; at the step before, which a ◀ from the halt draws
   * on the same rows, none of it, and the head on a cell of its own on each row. REG's window is shorter there, and
   * STACK's and HEAP's as long as at the halt: STACK's head moves back a cell along kept cells, and HEAP's box comes
   * off with no cell added or dropped, so neither is left to a draw that changes the row's length.
   */
  it('carry no box, word, description, head or cell of the step before', async () => {
    const { host, pane } = mount()
    const stack = (frameAt(1).window[LONG] as string).slice(0, -1)
    const halt: TmState = {
      ...frameAt(1),
      window: ['#111#', '_', stack, '#@1@1@1#', '_'],
      heads: [0, 0, TM_RADIUS + 1, 3, 0],
      result: [{ from: 1, to: 7 }],
    }
    const before: TmState = {
      ...halt,
      step: 0,
      window: ['_', '_', stack, '#@1@1@1#', '_'],
      heads: [0, 0, TM_RADIUS, 3, 0],
      result: null,
    }
    const at = NAMES.indexOf('HEAP')
    const cellCounts = (on: HTMLElement[]) => [LONG, at].map((i) => on[i]?.querySelectorAll('.cell').length)
    pane.setResult(true, false)
    pane.render(halt, stepText(1))
    const kept = rows(host)
    expect(
      {
        regBox: kept[0]?.querySelectorAll('.tm-result').length,
        word: host.querySelectorAll('.result-word').length,
        heapBox: kept[at]?.querySelectorAll('.tm-result').length,
        said: kept[at]?.getAttribute('aria-description'),
      },
      'precondition: the halt’s boxes, word and description',
    ).toEqual({ regBox: 1, word: 1, heapBox: 1, said: 'the result’s cells marked' })
    const counted = cellCounts(kept)

    pane.setResult(false, false)
    pane.render(before, stepText(0))
    const back = rows(host)
    expect(
      back.map((row, i) => row === kept[i]),
      'precondition: the step before is drawn on the same rows',
    ).toEqual(NAMES.map(() => true))
    expect(cellCounts(back), 'precondition: STACK and HEAP have as many cells as at the halt').toEqual(counted)
    expect(
      {
        boxes: host.querySelectorAll('.tm-result').length,
        word: host.querySelectorAll('.result-word').length,
        said: back[at]?.hasAttribute('aria-description'),
        heads: back.map((row) => row.querySelectorAll('.cell.head').length),
      },
      'what the rows carry at the step before',
    ).toEqual({ boxes: 0, word: 0, said: false, heads: NAMES.map(() => 1) })
    expect(
      back[LONG]?.querySelectorAll('.cell')[TM_RADIUS - 1]?.classList.contains('head'),
      'STACK’s head a cell back',
    ).toBe(true)
    expect(back.map(textOf), 'each row’s cells: REG one blank again, STACK and HEAP as at the halt').toEqual(
      before.window,
    )
  })

  /**
   * **A DRAW WITH NO FRAME TAKES THE ROWS OFF THE PAGE, AND THE KEPT ROWS WITH THEM**: kept, the next frame would be
   * drawn into rows no longer on the page.
   */
  it('are built anew at the frame after a draw with no frame', async () => {
    const { host, pane } = mount()
    pane.render(frameAt(0), stepText(0))
    pane.render(null, stepText(0))
    expect(rows(host), 'precondition: no rows with no frame').toHaveLength(0)
    pane.render(frameAt(1), stepText(1))
    expect(rows(host).map(textOf), 'each row’s cells at step 1').toEqual(frameAt(1).window)
  })
})

describe('a TM view’s tape rows under a new program', () => {
  /**
   * **A NEW PROGRAM'S TAPES START AT THEIR FIRST CELL** (the user's choice), as its rule table starts at its top: new
   * boxes, with every head on its tape's first cell, where the core's step 0 puts it, so following, on again for the
   * new program, has nothing to move them for. AND THE OLD ROWS STAY UNTIL ITS FIRST DRAW: a recompile swaps every view
   * to the new program's step 0 in one frame, which a view emptied in between would break.
   */
  it('start at the first cell, and the old rows stay until the new program’s first draw', async () => {
    const { host, pane } = mount()
    pane.render(frameAt(0), stepText(0))
    const cells = await scrolled(host)
    pane.setProgram({ ...MACHINE }, NAMES)
    expect(rows(host), 'the rows between the program and its first draw').toHaveLength(NAMES.length)
    const first = frameAt(0)
    pane.render(
      {
        ...first,
        heads: NAMES.map(() => 0),
        window_start: NAMES.map(() => 0),
        window: first.window.map((w, i) => (i === LONG ? STACK.slice(0, TM_RADIUS + 1) : w)),
      },
      stepText(0),
    )
    await frames()
    const now = scrollerOf(rows(host)[LONG] as HTMLElement)
    expect(
      { same: now === cells, left: now.scrollLeft },
      'STACK’s row’s box that scrolls under the new program, and where it is',
    ).toEqual({ same: false, left: 0 })
  })
})
