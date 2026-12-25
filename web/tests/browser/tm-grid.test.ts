import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { OVERSCAN, ROW_HEIGHT, TmPane } from '../../src/tm-pane'
import { ONE_RULE_PROGRAM } from '../node/tm-machines'
import { frame, idle, SHELL, stateTable, tmPane, tmWalk, until, walkInParts } from './harness'
import { mountTmFixture } from './tm-fixture'

/**
 * The rule table as a grid, and as a share of its view's height — Plan 7 part 4, spec §9.1 and §9.2
 * (accessibility items 3 and 4).
 *
 * THE SAMPLE'S TABLE IS TALLER THAN THE VIEW, which is what the key cases need: End has to move the active row
 * to a row the first draw did not render, so the window has to scroll to draw it.
 */

let view: EditorView

const SAMPLE = 'let x: Nat = 40; x + 2'

const rows = () => [...tmPane().querySelectorAll<HTMLElement>('.state-row')]
const rowCount = () => Number(stateTable().getAttribute('aria-rowcount'))
/** The row `aria-activedescendant` names, by its 0-based index over the whole table. */
const activeIndex = () => {
  const id = stateTable().getAttribute('aria-activedescendant')
  const cell = id === null ? null : document.getElementById(id)
  return cell === null ? null : Number(cell.closest('[role="row"]')?.getAttribute('aria-rowindex')) - 1
}

async function settled(src: string): Promise<void> {
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: src } })
  await until(idle, 'the app to settle')
  await until(() => rows().length > 0, 'the rule table to draw')
}

// ONE MOUNT FOR THE FILE, outside the `describe` blocks, so each runs alone under `-t`.
beforeAll(async () => {
  // TALL ENOUGH THAT THE TM VIEW HAS ROOM ABOVE ITS PANELS' FLOORS: the sharing is only visible there.
  await page.viewport(1280, 2400)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await settled(SAMPLE)
})

describe('the rule table as a grid', () => {
  it('is one tab stop, counted over the whole table, with one cell per row', () => {
    expect(stateTable().getAttribute('role')).toBe('grid')
    expect(stateTable().tabIndex).toBe(0)
    // The count is the whole table's, not the drawn window's: the spacer carries the same number in pixels.
    const spacer = tmPane().querySelector('.state-spacer') as HTMLElement
    expect(rowCount() * ROW_HEIGHT).toBe(Number.parseFloat(spacer.style.height))
    expect(rows().length).toBeLessThan(rowCount())
    for (const row of rows()) {
      expect(row.getAttribute('role')).toBe('row')
      const cells = row.querySelectorAll('[role="gridcell"]')
      expect(cells).toHaveLength(1)
      // `aria-rowindex` is 1-based, and a cell's id ends in the row's 0-based index.
      expect(cells[0]?.id.endsWith(`-${Number(row.getAttribute('aria-rowindex')) - 1}`)).toBe(true)
    }
  })

  it('holds a state’s name in the one element its marks are drawn on, and gives a rule row none', () => {
    const states = rows().filter((r) => r.classList.contains('is-state'))
    const rules = rows().filter((r) => r.classList.contains('is-rule'))
    expect(states.length, 'precondition: a state drawn').toBeGreaterThan(0)
    expect(rules.length, 'precondition: a rule drawn').toBeGreaterThan(0)
    for (const row of states) {
      const names = [...row.querySelectorAll('.state-cell > .row-name')]
      expect(names.map((n) => n.textContent)).toEqual([row.textContent])
    }
    expect(rules.flatMap((r) => [...r.querySelectorAll('.row-name')])).toEqual([])
  })

  it('says which state is current and which rule fires next', async () => {
    // At step 0, where a run opens (`History`), a rule fires next; at the frontier the machine sits in `halt`, where
    // none does.
    await until(() => tmPane().querySelector('.state-row.is-next') !== null, 'a rule to be about to fire')
    const current = stateTable().querySelectorAll('[aria-current="step"]')
    expect(current).toHaveLength(1)
    expect(current[0]?.classList.contains('is-current')).toBe(true)
    const next = tmPane().querySelector('.state-row.is-next > [role="gridcell"]') as HTMLElement
    expect(next.dataset.marks).toBe('fires next')
    // THE WORDS ARE READ, AND ARE NOT THE ROW'S TEXT: generated content carries them.
    expect(getComputedStyle(next, '::before').content).toBe('"fires next"')
    expect(next.textContent).not.toContain('fires next')
  })

  it('moves the active row by index, past the rows the table has drawn', async () => {
    stateTable().focus()
    await userEvent.keyboard('{End}')
    const last = rowCount() - 1
    expect(activeIndex()).toBe(last)
    // The window scrolled to draw it: the first row drawn is no longer the table's first.
    expect(Number(rows()[0]?.getAttribute('aria-rowindex'))).toBeGreaterThan(1)
    await userEvent.keyboard('{Home}')
    expect(activeIndex()).toBe(0)
    await userEvent.keyboard('{ArrowDown}')
    expect(activeIndex()).toBe(1)
    await userEvent.keyboard('{PageDown}')
    const paged = activeIndex() ?? 0
    expect(paged).toBeGreaterThan(2)
    await userEvent.keyboard('{PageUp}')
    expect(activeIndex()).toBe(1)
    // Keys that scrolled took the table off the machine: following is detached, and its toggle is unpressed.
    const reattach = tmPane().querySelector('.table-reattach') as HTMLButtonElement
    expect(reattach.disabled).toBe(false)
    expect(reattach.getAttribute('aria-pressed')).toBe('false')
    // Following again scrolls the view back to the current state, near the table's top, and an active row left
    // at the far end comes with it: still named, so still a row the table has drawn.
    await userEvent.keyboard('{End}')
    reattach.click()
    expect(reattach.getAttribute('aria-pressed')).toBe('true')
    const now = activeIndex()
    expect(now).not.toBeNull()
    expect(now).toBeLessThan(last)
  })

  it("links the active row's state on Enter, as a click does", async () => {
    // `pc0`, the first state the program owns: the table opens on `halt` and `overflow`, which belong to no
    // construct and so link nothing.
    stateTable().focus()
    await userEvent.keyboard('{Home}')
    const pc0 = rows().find((r) => r.textContent === 'pc0') as HTMLElement
    const at = Number(pc0.getAttribute('aria-rowindex')) - 1
    for (let i = 0; i < at; i += 1) await userEvent.keyboard('{ArrowDown}')
    expect(activeIndex()).toBe(at)
    expect(tmPane().querySelector('.state-row.is-linked')).toBeNull()
    await userEvent.keyboard('{Enter}')
    await until(() => tmPane().querySelector('.state-row.is-linked') !== null, 'the state to be linked')
    expect(
      tmPane()
        .querySelector(`[aria-rowindex="${at + 1}"]`)
        ?.classList.contains('is-linked'),
    ).toBe(true)
  })
})

describe('the tapes (spec §9.3)', () => {
  it('are labelled groups that say where each head is and what it reads', () => {
    const tapes = [...tmPane().querySelectorAll<HTMLElement>('.tape')]
    expect(tapes).toHaveLength(5)
    for (const tape of tapes) {
      expect(tape.getAttribute('role')).toBe('group')
      const name = tape.querySelector('.tape-label')?.textContent
      const head = tape.querySelector('.cell.head')?.textContent
      const said = head === '_' ? 'blank' : head
      expect(tape.getAttribute('aria-label')).toMatch(new RegExp(`^tape ${name}, head at cell \\d+, reading ${said}$`))
    }
  })
})

describe("the rule table's height is its view's (spec §9.1)", () => {
  it('shares the view with the state diagram, two to one, and fills it', () => {
    // No `max-height` of its own: the view's flex layout is what bounds it.
    expect(getComputedStyle(stateTable()).maxHeight).toBe('none')
    const diagram = tmPane().querySelector('[data-panel="diagram"]') as HTMLElement
    // The last open panel runs to the view's bottom edge, and the view does not scroll.
    expect(Math.abs(tmPane().getBoundingClientRect().bottom - diagram.getBoundingClientRect().bottom)).toBeLessThan(2)
    expect(tmPane().scrollHeight).toBeLessThanOrEqual(tmPane().clientHeight + 1)
    const ratio =
      stateTable().getBoundingClientRect().height /
      (diagram.querySelector('.state-diagram') as HTMLElement).getBoundingClientRect().height
    expect(ratio).toBeGreaterThan(1.6)
    expect(ratio).toBeLessThan(2.4)
    // And every row the table shows is drawn: the rows reach the table's own bottom edge.
    const drawn = rows().at(-1)?.getBoundingClientRect().bottom ?? 0
    expect(drawn).toBeGreaterThanOrEqual(stateTable().getBoundingClientRect().bottom - 1)
  })

  it('gives the state diagram one share as it opens, and redraws the rows when its share changes', async () => {
    // Following, to begin with: the keys above took the table off the machine.
    const reattach = tmPane().querySelector('.table-reattach') as HTMLButtonElement
    if (!reattach.disabled && reattach.getAttribute('aria-pressed') === 'false') reattach.click()
    // **AT A STEP WHOSE ROW IS PAST THE TABLE'S TOP, CHOSEN RATHER THAN CAUGHT.** The check below needs the table
    // scrolled at least `OVERSCAN` rows, or the window's first row is clamped at the top and its last runs further
    // past the edge; following puts the table wherever the current state is. So the recording finishes, which the
    // run's result says, and the run is walked from step 0 to its first step in `wl1s2.blank`, the first state it
    // reaches whose row sits that far down.
    await until(idle, 'the run to finish recording')
    for (const part of walkInParts(tmWalk(tmPane, / · wl1s2\.blank$/, 'in wl1s2.blank', true), [])) await part()
    expect(stateTable().scrollTop).toBeGreaterThanOrEqual(OVERSCAN * ROW_HEIGHT)
    // THE DIAGRAM CLOSED FIRST, so the table holds the view alone and its rows are drawn for that height.
    const diagram = tmPane().querySelector('[data-panel="diagram"]') as HTMLElement
    const toggle = diagram.querySelector('button[aria-expanded]') as HTMLButtonElement
    toggle.click()
    await until(() => diagram.dataset.open === 'false', 'the state diagram to close')
    await frame()
    await frame()
    const tableBefore = stateTable().getBoundingClientRect().height
    const bottom = () => stateTable().getBoundingClientRect().bottom
    const lastRow = () => rows().at(-1)?.getBoundingClientRect().bottom ?? 0
    // **EVERY OTHER WAY IN TO THE TABLE'S DRAW IS HELD WHILE THE SHARES CHANGE** — `render`, `setLink` and
    // `setProgram`, the pane's public callers of it — so the rows can follow the table only through its resize
    // observer. A frame the run draws and a link a toggle's focus moves would each draw the rows for whatever height
    // the table has then, and would let this pass with no observer at all.
    const { render, setLink, setProgram } = TmPane.prototype
    Object.assign(TmPane.prototype, { render: () => undefined, setLink: () => undefined, setProgram: () => undefined })
    try {
      toggle.click()
      await until(() => stateTable().getBoundingClientRect().height < tableBefore, 'the table to give up a share')
      await frame()
      await frame()
      const table = stateTable().getBoundingClientRect().height
      const shown = (diagram.querySelector('.state-diagram') as HTMLElement).getBoundingClientRect().height
      // Two shares against one of the space the headers leave; the headers are why it is not exactly 2.
      expect(table / shown).toBeGreaterThan(1.6)
      expect(table / shown).toBeLessThan(2.4)
      // THE CHECK BELOW HOLDS ONLY IF THE ROWS DO NOT ALREADY COVER THE GROWTH. `visibleWindow` draws `OVERSCAN`
      // rows past the last row seen, so a window drawn for the smaller table ends less than `OVERSCAN + 2` rows
      // below its edge; rows left over from the larger table would reach past it, and no draw could be seen.
      expect(lastRow()).toBeLessThan(bottom() + (OVERSCAN + 2) * ROW_HEIGHT)
      // Closing the diagram hands its share back, and the rows drawn follow the table down to its new bottom
      // edge within the frame that resized it — not polled, two frames on.
      toggle.click()
      await frame()
      await frame()
      expect(stateTable().getBoundingClientRect().height).toBeGreaterThan(table)
      expect(lastRow()).toBeGreaterThanOrEqual(bottom() - 1)
    } finally {
      Object.assign(TmPane.prototype, { render, setLink, setProgram })
    }
    // AND STILL FOLLOWING: the table grew, the draw moved its scroll to keep the current row centred, and that
    // write's own `scroll` event is not the user taking control. Nothing clamps here, the rows running far past
    // the table's end; `tm-follow-clamp.test.ts` holds a clamp.
    await frame()
    expect(reattach.disabled).toBe(false)
    expect(reattach.getAttribute('aria-pressed')).toBe('true')
  })
})

describe('a rule row', () => {
  it('reads a character rule tape by tape, under its state’s', async () => {
    const rules = [{ read: ['a'], write: [null], moves: ['R' as const], next: 0 }]
    const states = [{ name: 'pc0', accept: false, rules, instr: null }]
    const { host } = mountTmFixture({ ...ONE_RULE_PROGRAM, states }, ['t'], { width: 600, height: 600 })
    await frame()
    await frame()
    expect([...host.querySelectorAll('.state-row')].map((row) => [row.className, row.textContent])).toEqual([
      ['state-row is-state is-active', 'pc0'],
      ['state-row is-rule', '[a] → [*] R → pc0'],
    ])
  })
})
