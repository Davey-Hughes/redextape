import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { watchCutText } from '../../src/cut-text'
import type { PaneEvents } from '../../src/pane-chrome'
import type { RxmPanels } from '../../src/rxm-pane'
import { RxmPane } from '../../src/rxm-pane'
import { TmPane } from '../../src/tm-pane'
import type { RxmProgram, TmProgram } from '../../src/types'
import { boxWord, FACT3, frameOf, listWord, valueWord } from '../node/rxm-fixtures'
import { controlState, frames, inertEvents, panelOf, until } from './harness'

/**
 * The rxm view on its own (Plan 7 part 5 spec §6), built as `tm-follow-clamp.test.ts` builds a TM view: a host sized by
 * hand, the pane's events stubbed, and frames written by hand in the shape `RxmState::window` produces. The app-level
 * suite drives the same view from a real compile.
 */

const CONTROLS = controlState(true, 'step 3 of 55')

/**
 * A view in a host `height` pixels tall and `width` wide, attached to the page, with `program` set: 800 px by default,
 * the medium arrangement (`machine-row.ts`), registers and call stack side by side over the heap.
 */
function mount(
  program: RxmProgram | null,
  on: PaneEvents = inertEvents(),
  height = 900,
  width = 800,
  panels: RxmPanels = {},
) {
  const host = document.createElement('section')
  host.className = 'pane'
  host.dataset.kind = 'rxm'
  host.style.height = `${height}px`
  host.style.width = `${width}px`
  document.body.append(host)
  const pane = new RxmPane(host, on, panels)
  pane.setProgram(program)
  return { host, pane }
}

const listing = (host: HTMLElement) => host.querySelector('.rxm-listing') as HTMLElement
const rows = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('.rxm-row')]
const rowText = (r: HTMLElement) => (r.querySelector('.rxm-cell') as HTMLElement).textContent
/** The drawn row showing instruction `pc`, found by its text since rows are rebuilt on every draw. */
const rowOfPc = (host: HTMLElement, pc: number) => rows(host).find((r) => rowText(r)?.startsWith(`pc${pc}`) === true)
const registers = (host: HTMLElement) =>
  [...host.querySelectorAll<HTMLElement>('.rxm-register')].map((r) => ({
    name: r.querySelector('dt')?.textContent,
    value: r.querySelector('dd')?.textContent,
    said: r.querySelector('dd')?.getAttribute('aria-description') ?? null,
    changed: r.classList.contains('is-changed'),
    unwritten: r.classList.contains('is-unwritten'),
  }))
/** Whether instruction `pc`'s row is drawn inside the listing's box, where the user sees it. */
function inView(host: HTMLElement, pc: number): boolean {
  const row = rowOfPc(host, pc)
  if (row === undefined) return false
  const r = row.getBoundingClientRect()
  const box = listing(host).getBoundingClientRect()
  return r.top >= box.top - 0.5 && r.bottom <= box.bottom + 0.5
}
const lines = (host: HTMLElement, selector: string) =>
  [...host.querySelectorAll<HTMLElement>(`${selector} > li`)].map((li) => li.textContent)

/** A long straight-line program, so the listing has somewhere to scroll: `li r0, #i` 400 times, then `halt`. */
const LONG: RxmProgram = {
  listing: [...Array.from({ length: 400 }, (_, i) => `li\tr0, #${i}`), 'halt'],
  labels: [],
}

/** The least a TM view draws a rule table for: one state, so one row. */
const ONE_STATE: TmProgram = {
  states: [{ name: 'q0', accept: true, rules: [], instr: null }],
  alphabet: ['_'],
  tapes: 1,
  width: 4,
  start: 0,
  listing: [],
  labels: [],
  symbolic: null,
}

// A VIEWPORT AS WIDE AS A VIEW: the default is 414 pixels, narrower than the hosts below, and a real click aimed at the
// middle of a row that runs past the page's edge lands on nothing.
beforeAll(async () => {
  await page.viewport(1280, 1000)
  watchCutText(document)
})

afterEach(() => {
  document.body.innerHTML = ''
})

describe('the rxm listing', () => {
  it('draws each label above the instruction it names, and each instruction as pc, mnemonic and operands', () => {
    const { host } = mount(FACT3)
    expect(listing(host).getAttribute('role')).toBe('grid')
    expect(listing(host).getAttribute('aria-rowcount')).toBe('25')
    const drawn = rows(host).map(rowText)
    expect(drawn.slice(0, 3)).toEqual(['pc0jmp skip1', 'fact.0:', 'pc1mov r0, a0'])
    expect(rows(host)[1]?.classList.contains('is-label')).toBe(true)
    expect(rowOfPc(host, 5)?.querySelector('.rxm-mnemonic')?.textContent).toBe('jz')
  })

  it('holds an instruction’s pc in the one element its marks are drawn on, and gives a label row none', () => {
    const { host } = mount(FACT3)
    const names = [...(rowOfPc(host, 2) as HTMLElement).querySelectorAll('.row-name')]
    expect(names.map((n) => n.textContent)).toEqual(['pc2'])
    expect(names[0]?.parentElement?.className).toBe('rxm-pc')
    const label = rows(host)[1] as HTMLElement
    expect(label.classList.contains('is-label'), 'precondition: a label row').toBe(true)
    expect(label.querySelector('.row-name')).toBeNull()
  })

  it('starts every mnemonic of a listing in one column, a character past its longest pc and at least five in', async () => {
    const { host, pane } = mount(LONG)
    const box = (pc: number, part: string) =>
      ((rowOfPc(host, pc) as HTMLElement).querySelector(part) as HTMLElement).getBoundingClientRect()
    const mnemonicLeft = (pc: number) => box(pc, '.rxm-mnemonic').left
    /** The characters from the start of instruction `pc`'s name to its mnemonic. */
    const column = (pc: number) => {
      const name = box(pc, '.row-name')
      return (mnemonicLeft(pc) - name.left) / (name.width / `pc${pc}`.length)
    }
    const left = mnemonicLeft(9)
    expect(column(9), 'a listing to pc400').toBeCloseTo(6, 1)
    listing(host).scrollTop = 95 * 24
    await until(() => rowOfPc(host, 99) !== undefined && rowOfPc(host, 100) !== undefined)
    expect(mnemonicLeft(99), 'pc99’s mnemonic under pc9’s').toBeCloseTo(left, 2)
    expect(mnemonicLeft(100), 'pc100’s mnemonic under pc9’s').toBeCloseTo(left, 2)
    // THE MARK'S GROUND REACHES 2PX ROUND THE NAME, which `marks.test.ts` holds.
    expect(mnemonicLeft(100) - box(100, '.row-name').right).toBeGreaterThan(2)

    for (const [last, columns] of [
      [9, 5],
      [20, 5],
      [99, 5],
      [100, 6],
      [1000, 7],
    ] as const) {
      pane.setProgram({ listing: Array.from({ length: last + 1 }, (_, i) => `li\tr0, #${i}`), labels: [] })
      await until(() => rowOfPc(host, 0) !== undefined)
      expect(column(0), `a listing to pc${last}`).toBeCloseTo(columns, 1)
    }
  })

  it('colours syntax tokens with palette variables and keeps row text lossless', () => {
    const { host } = mount({
      listing: ['li\tr0, #40', 'mov\tr0, a0', 'jmp\tskip1'],
      labels: [
        ['fact.0', 1],
        ['skip1', 2],
      ],
    })
    // EVERY COLOUR APART, so no check passes because two palette colours agree: in every built-in palette the name
    // colour is the text colour, and in the default one the punctuation grey is the dim text's.
    const apart = ['--fg-dim', '--tok-ident', '--tok-punct', '--tok-operator', '--tok-nat', '--tok-keyword']
    for (const [i, name] of apart.entries()) host.style.setProperty(name, `rgb(${i + 1}, ${i + 1}, ${i + 1})`)
    const box = listing(host)
    const tokenColor = (varName: string) => {
      const probe = document.createElement('span')
      probe.style.color = `var(${varName})`
      box.append(probe)
      const colour = getComputedStyle(probe).color
      probe.remove()
      return colour
    }
    expect(new Set(apart.map(tokenColor)).size, 'precondition: the colours apart').toBe(apart.length)

    expect(rows(host).map(rowText)).toEqual(['pc0li r0, #40', 'fact.0:', 'pc1mov r0, a0', 'skip1:', 'pc2jmp skip1'])

    const liRow = rowOfPc(host, 0) as HTMLElement
    const mnem = liRow.querySelector<HTMLElement>('.rxm-mnemonic.listing-tok-mnemonic') as HTMLElement
    const reg = liRow.querySelector<HTMLElement>('.rxm-operands .listing-tok-reg') as HTMLElement
    const punct = liRow.querySelector<HTMLElement>('.rxm-operands .listing-tok-punct') as HTMLElement
    const imm = liRow.querySelector<HTMLElement>('.rxm-operands .listing-tok-imm') as HTMLElement

    expect(mnem).not.toBeNull()
    expect(reg).not.toBeNull()
    expect(punct).not.toBeNull()
    expect(imm).not.toBeNull()

    expect(getComputedStyle(mnem).color).toBe(tokenColor('--tok-keyword'))
    expect(Number(getComputedStyle(mnem).fontWeight)).toBeGreaterThanOrEqual(600)
    expect(getComputedStyle(reg).color).toBe(tokenColor('--tok-operator'))
    expect(getComputedStyle(imm).color).toBe(tokenColor('--tok-nat'))
    expect(getComputedStyle(punct).color).toBe(tokenColor('--tok-punct'))

    const jmpRow = rowOfPc(host, 2) as HTMLElement
    const opSym = jmpRow.querySelector<HTMLElement>('.rxm-operands .listing-tok-sym') as HTMLElement
    expect(opSym).not.toBeNull()
    expect(opSym.textContent).toBe('skip1')
    expect(getComputedStyle(opSym).color).toBe(tokenColor('--tok-ident'))
    expect(getComputedStyle(opSym).fontWeight).toBe('600')

    const labelRow = rows(host).find((r) => rowText(r) === 'fact.0:') as HTMLElement
    const labelSym = labelRow.querySelector<HTMLElement>('.rxm-label .listing-tok-sym') as HTMLElement
    const labelPunct = labelRow.querySelector<HTMLElement>('.rxm-label .listing-tok-punct') as HTMLElement
    expect(labelSym).not.toBeNull()
    expect(labelPunct).not.toBeNull()
    expect(labelSym.textContent).toBe('fact.0')
    expect(labelPunct.textContent).toBe(':')
    expect(getComputedStyle(labelSym).color).toBe(tokenColor('--tok-ident'))
    expect(getComputedStyle(labelSym).fontWeight).toBe('600')
    expect(getComputedStyle(labelPunct).color).toBe(tokenColor('--tok-punct'))
  })

  it('produces no stray spaces around punctuation in cut-text tooltips', async () => {
    const { host } = mount(
      {
        listing: ['li\tr0, #40', 'mov\tr0, a0', 'jmp\tskip1'],
        labels: [
          ['fact.0', 1],
          ['skip1', 2],
        ],
      },
      inertEvents(),
      900,
      55,
    )
    await frames()
    const cellAt = (i: number) => rows(host)[i]?.querySelector('.rxm-cell') as HTMLElement
    const hoverTitle = async (i: number) => {
      const cell = cellAt(i)
      await userEvent.hover(cell, { position: { x: 4, y: cell.getBoundingClientRect().height / 2 } })
      return cell.title
    }
    expect(await hoverTitle(0)).toBe('pc0 li r0, #40')
    expect(await hoverTitle(1)).toBe('fact.0:')
    expect(await hoverTitle(2)).toBe('pc1 mov r0, a0')
    expect(await hoverTitle(4)).toBe('pc2 jmp skip1')
  })

  it('marks the instruction about to run, and says "runs next" in words, not colour alone', () => {
    const { host, pane } = mount(FACT3)
    pane.render(frameOf({ pc: 13, next: 13 }), CONTROLS)
    const next = rowOfPc(host, 13) as HTMLElement
    expect(next.classList.contains('is-next')).toBe(true)
    expect(next.getAttribute('aria-current')).toBe('step')
    const cell = next.querySelector('.rxm-cell') as HTMLElement
    expect(getComputedStyle(cell, '::before').content).toBe('"runs next"')
    expect(host.querySelectorAll('.rxm-row.is-next')).toHaveLength(1)
  })

  it('marks nothing as running next once the run has ended', () => {
    const { host, pane } = mount(FACT3)
    pane.render(frameOf({ pc: 20, next: null }), CONTROLS)
    expect(host.querySelector('.rxm-row.is-next')).toBeNull()
  })

  // ⏭ FROM STEP 0 DRAWS THE END AND NO STEP BETWEEN: the end's own draw must bring its row into view.
  it('scrolls the instruction the run ended at into view once it has ended, marking it as nothing', () => {
    const { host, pane } = mount(LONG)
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    expect(inView(host, 400), 'precondition: the halt out of view at step 0').toBe(false)
    pane.render(frameOf({ step: 401, pc: 400, next: null }), CONTROLS)
    expect(inView(host, 400), 'the halt in view at the end').toBe(true)
    expect(host.querySelector('.rxm-row.is-next')).toBeNull()
    expect(host.querySelector('.rxm-row[aria-current]')).toBeNull()
    expect(host.querySelector('.rxm-cell[data-marks]')).toBeNull()
  })

  it('leaves a listing the user scrolled away where they left it at the end, and "follow current instruction" brings the end into view', async () => {
    const { host, pane } = mount(LONG)
    const reattach = () => panelOf(host, 'listing').querySelector('.table-reattach') as HTMLButtonElement
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    listing(host).scrollTop = 2400
    await until(
      () => !reattach().disabled && reattach().getAttribute('aria-pressed') === 'false',
      'a user scroll to stop following',
    )
    const left = listing(host).scrollTop
    pane.render(frameOf({ step: 401, pc: 400, next: null }), CONTROLS)
    expect(listing(host).scrollTop, 'the box where the user left it').toBe(left)
    expect(inView(host, 400), 'the halt out of view while detached').toBe(false)
    expect(reattach().disabled, 'follow current instruction enabled while detached').toBe(false)
    expect(reattach().getAttribute('aria-pressed'), 'follow current instruction unpressed while detached').toBe('false')
    expect(reattach().title).toBe('follow current instruction')
    await userEvent.click(reattach())
    expect(reattach().disabled).toBe(false)
    expect(reattach().getAttribute('aria-pressed')).toBe('true')
    expect(inView(host, 400), 'the halt in view once following again').toBe(true)
  })

  it('follows the instruction about to run, stops at a user scroll, and follows again on "follow current instruction"', async () => {
    const { host, pane } = mount(LONG)
    const reattach = () => panelOf(host, 'listing').querySelector('.table-reattach') as HTMLButtonElement
    pane.render(frameOf({ pc: 300, next: 300 }), CONTROLS)
    expect(rowOfPc(host, 300)).toBeDefined()
    expect(reattach().hidden).toBe(false)
    expect(reattach().disabled).toBe(false)
    expect(reattach().getAttribute('aria-pressed')).toBe('true')
    listing(host).scrollTop = 0
    await until(
      () => !reattach().disabled && reattach().getAttribute('aria-pressed') === 'false',
      'a user scroll to stop following',
    )
    pane.render(frameOf({ pc: 301, next: 301 }), CONTROLS)
    expect(rowOfPc(host, 301)).toBeUndefined()
    await userEvent.click(reattach())
    expect(reattach().disabled).toBe(false)
    expect(reattach().getAttribute('aria-pressed')).toBe('true')
    expect(rowOfPc(host, 301)).toBeDefined()
  })

  it('keeps focus on the permanent follow toggle when clicked to re-attach', async () => {
    const { host, pane } = mount(LONG)
    const reattach = panelOf(host, 'listing').querySelector('.table-reattach') as HTMLButtonElement
    pane.render(frameOf({ pc: 300, next: 300 }), CONTROLS)
    listing(host).scrollTop = 0
    await until(
      () => !reattach.disabled && reattach.getAttribute('aria-pressed') === 'false',
      'a user scroll to stop following',
    )
    reattach.focus()
    expect(document.activeElement).toBe(reattach)
    await userEvent.keyboard('{Enter}')
    expect(reattach.hidden).toBe(false)
    expect(reattach.disabled).toBe(false)
    expect(reattach.getAttribute('aria-pressed')).toBe('true')
    expect(document.activeElement).toBe(reattach)
  })

  it('unfollows when active follow is clicked, holds position across steps, and re-attaches when clicked again', async () => {
    const { host, pane } = mount(LONG)
    const reattach = panelOf(host, 'listing').querySelector('.table-reattach') as HTMLButtonElement
    pane.render(frameOf({ step: 0, pc: 300, next: 300 }), CONTROLS)
    expect(reattach.disabled).toBe(false)
    expect(reattach.getAttribute('aria-pressed')).toBe('true')
    expect(reattach.title).toBe('follow current instruction')
    const followedTop = listing(host).scrollTop
    expect(followedTop).toBeGreaterThan(0)

    await userEvent.click(reattach)
    expect(reattach.disabled).toBe(false)
    expect(reattach.getAttribute('aria-pressed')).toBe('false')
    expect(document.activeElement).toBe(reattach)

    // Stepping far away does not snap the scroll position back while unfollowed.
    pane.render(frameOf({ step: 1, pc: 10, next: 10 }), CONTROLS)
    expect(listing(host).scrollTop).toBe(followedTop)
    expect(rowOfPc(host, 10)).toBeUndefined()

    // Clicking again re-attaches and scrolls immediately to the current instruction.
    await userEvent.click(reattach)
    expect(reattach.disabled).toBe(false)
    expect(reattach.getAttribute('aria-pressed')).toBe('true')
    expect(inView(host, 10)).toBe(true)
  })

  it('disables the follow toggle when the listing panel closes or has no program', async () => {
    const { host, pane } = mount(LONG)
    const reattach = panelOf(host, 'listing').querySelector('.table-reattach') as HTMLButtonElement
    const toggle = panelOf(host, 'listing').querySelector('.panel-toggle') as HTMLButtonElement
    pane.render(frameOf({ step: 0, pc: 10, next: 10 }), CONTROLS)
    expect(reattach.disabled).toBe(false)
    expect(reattach.getAttribute('aria-pressed')).toBe('true')
    expect(reattach.title).toBe('follow current instruction')

    await userEvent.click(toggle)
    expect(reattach.disabled).toBe(true)
    expect(reattach.getAttribute('aria-pressed')).toBe('false')
    expect(reattach.title).toBe('open the panel to follow')

    await userEvent.click(toggle)
    expect(reattach.disabled).toBe(false)
    expect(reattach.getAttribute('aria-pressed')).toBe('true')
    expect(reattach.title).toBe('follow current instruction')

    pane.setProgram(null)
    expect(reattach.disabled).toBe(true)
    expect(reattach.getAttribute('aria-pressed')).toBe('false')
    expect(reattach.title).toBe('nothing to follow')
  })

  it('gives two rxm views and two TM views on one page distinct grid cell ids', () => {
    const first = listing(mount(FACT3).host)
    const second = listing(mount(FACT3).host)
    const tmTable = () => {
      const tmHost = document.createElement('section')
      tmHost.className = 'pane'
      tmHost.dataset.kind = 'tm'
      tmHost.style.height = '600px'
      document.body.append(tmHost)
      new TmPane(tmHost, inertEvents()).setProgram(ONE_STATE, ['t'])
      return tmHost.querySelector('.state-table') as HTMLElement
    }
    const table = tmTable()
    const otherTable = tmTable()

    const cellIds = (grid: HTMLElement) => [...grid.querySelectorAll('[role="gridcell"]')].map((cell) => cell.id)
    expect(cellIds(first)[0]).toMatch(/^rxm-grid-\d+-0$/)
    expect(cellIds(second)[0]).toMatch(/^rxm-grid-\d+-0$/)
    expect(cellIds(table)[0]).toMatch(/^tm-grid-\d+-0$/)
    expect(cellIds(otherTable)[0]).toMatch(/^tm-grid-\d+-0$/)
    const all = [first, second, table, otherTable].flatMap(cellIds)
    expect(new Set(all).size).toBe(all.length)
    // `aria-activedescendant` is read by id across the whole page, so each grid's must land in that grid.
    for (const grid of [first, second, table, otherTable]) {
      const active = document.getElementById(grid.getAttribute('aria-activedescendant') ?? '')
      expect(active?.closest('[role="grid"]')).toBe(grid)
    }
  })

  it('links the instruction a real click lands on, from the focus elsewhere, and a label row links nothing', async () => {
    const linkInstr = vi.fn()
    const { host, pane } = mount(FACT3, inertEvents({ linkInstr }))
    pane.render(frameOf({ pc: 0, next: 0 }), CONTROLS)
    const elsewhere = document.createElement('button')
    document.body.prepend(elsewhere)
    elsewhere.focus()
    await userEvent.click(rowOfPc(host, 4) as HTMLElement)
    expect(linkInstr).toHaveBeenCalledExactlyOnceWith(4)
    expect(document.activeElement).toBe(listing(host))
    const label = rows(host).find((r) => rowText(r) === 'else2:') as HTMLElement
    await userEvent.click(label)
    expect(linkInstr).toHaveBeenCalledTimes(1)
  })

  it('links the active instruction on Enter', async () => {
    const linkInstr = vi.fn()
    const { host } = mount(FACT3, inertEvents({ linkInstr }))
    listing(host).focus()
    // Row 2 is pc1, under `fact.0`.
    await userEvent.keyboard('{ArrowDown}{ArrowDown}{Enter}')
    expect(linkInstr).toHaveBeenCalledExactlyOnceWith(1)
  })

  it('marks a link and the running focus on their instructions, and holds a link made elsewhere until the run moves', () => {
    const { host, pane } = mount(LONG)
    pane.render(frameOf({ pc: 0, next: 0 }), CONTROLS)
    pane.setLink([350, 351], true)
    expect(rowOfPc(host, 350)?.classList.contains('is-linked')).toBe(true)
    expect(rowOfPc(host, 351)?.classList.contains('is-linked')).toBe(true)
    pane.render(frameOf({ pc: 0, next: 0 }), CONTROLS)
    expect(rowOfPc(host, 350), 'a redraw of the same step keeps the link in view').toBeDefined()
    pane.setFocus([2])
    pane.render(frameOf({ step: 1, pc: 1, next: 1 }), CONTROLS)
    // The run moved: following the running instruction brought the listing back to the top.
    expect(rowOfPc(host, 2)?.classList.contains('is-focus')).toBe(true)
    expect(rowOfPc(host, 350)).toBeUndefined()
  })

  it('holds a link made elsewhere through a redraw of the same step, and releases it on a new step whose instruction about to run is the same', () => {
    const { host, pane } = mount(LONG)
    pane.render(frameOf({ pc: 0, next: 0 }), CONTROLS)
    pane.setLink([350, 351], true)
    expect(rowOfPc(host, 350)?.classList.contains('is-linked')).toBe(true)
    pane.render(frameOf({ pc: 0, next: 0 }), CONTROLS)
    expect(rowOfPc(host, 350), 'a redraw of the same step keeps the link in view').toBeDefined()
    // A NEW step whose instruction about to run is the same — a jump to itself — still moved the run: the hold is
    // keyed on the step (`ListingPanel.#listingRows`'s `frame`), not on the followed row, so following brings the
    // listing back to the top and the linked rows leave the drawn window.
    pane.render(frameOf({ step: 1, pc: 0, next: 0 }), CONTROLS)
    expect(rowOfPc(host, 0)).toBeDefined()
    expect(rowOfPc(host, 350)).toBeUndefined()
  })

  it('scrolls to the first of a link’s instructions without sorting them', () => {
    const { host, pane } = mount(LONG)
    pane.render(frameOf({ pc: 0, next: 0 }), CONTROLS)
    const sort = vi.spyOn(Array.prototype, 'sort')
    let sorted: number[]
    try {
      pane.setLink([399, 350, 351], true)
      sorted = sort.mock.contexts.map((array) => (array as unknown[]).length)
    } finally {
      sort.mockRestore()
    }
    expect(sorted).not.toContain(3)
    expect(inView(host, 350)).toBe(true)
    expect(inView(host, 399)).toBe(false)
  })

  it('draws neither the link nor the running focus of the program before', () => {
    const { host, pane } = mount(LONG)
    pane.setLink([1], false)
    pane.setFocus([2])
    pane.render(frameOf({ pc: 0, next: 0 }), CONTROLS)
    expect(rowOfPc(host, 1)?.classList.contains('is-linked'), 'the link is drawn').toBe(true)
    expect(rowOfPc(host, 2)?.classList.contains('is-focus'), 'the focus is drawn').toBe(true)
    pane.setProgram({ listing: ['li\tr0, #7', 'li\tr0, #8', 'li\tr0, #9', 'halt'], labels: [] })
    pane.render(frameOf({ pc: 0, next: 0 }), CONTROLS)
    expect(rowOfPc(host, 1)?.classList.contains('is-linked'), 'the new program holds no link').toBe(false)
    expect(rowOfPc(host, 2)?.classList.contains('is-focus'), 'the new program holds no focus').toBe(false)
  })

  it('clears on a program that is not there', () => {
    const { host, pane } = mount(FACT3)
    pane.setProgram(null)
    expect(rows(host)).toHaveLength(0)
    expect(listing(host).hasAttribute('aria-rowcount')).toBe(false)
  })
})

describe('the registers', () => {
  it('show pc, rr, the arguments and the locals, each word read by its tag', () => {
    const { host, pane } = mount(FACT3)
    pane.render(
      frameOf({
        pc: 7,
        rr: listWord('2'),
        args: [valueWord('18446744073709551615')],
        locals: [listWord('0'), boxWord('1')],
        written: [true, true],
      }),
      CONTROLS,
    )
    expect(registers(host).map((r) => [r.name, r.value])).toEqual([
      ['pc', '7'],
      ['rr', '#2'],
      ['a0', '18446744073709551615'],
      ['r0', 'nil'],
      ['r1', 'box #1'],
    ])
  })

  it('mark the register the last instruction wrote, in words as well as by shape', () => {
    const { host, pane } = mount(FACT3)
    pane.render(frameOf({ locals: [valueWord('1'), valueWord('2')], written: [true, true], wrote: 'r1' }), CONTROLS)
    const r1 = registers(host).find((r) => r.name === 'r1')
    expect(r1).toMatchObject({ changed: true, said: 'changed by the last instruction' })
    expect(registers(host).filter((r) => r.changed)).toHaveLength(1)
  })

  it('dim a local the call has not written, mark it ·, and say it is left over from the caller', () => {
    const { host, pane } = mount(FACT3)
    pane.render(frameOf({ depth: 1, locals: [valueWord('3'), valueWord('9')], written: [true, false] }), CONTROLS)
    const r1 = registers(host).find((r) => r.name === '· r1')
    expect(r1).toMatchObject({ unwritten: true, said: 'left over from caller' })
    expect(host.querySelector('.rxm-legend')?.textContent).toBe('· left over from caller')
    const r0 = registers(host).find((r) => r.name === 'r0')
    expect(r0).toMatchObject({ unwritten: false, said: null })
  })

  it('say how many registers are past the window', () => {
    const { host, pane } = mount(FACT3)
    pane.render(
      frameOf({ locals: [valueWord('1')], written: [true], locals_len: 70, args: [valueWord('1')], args_len: 17 }),
      CONTROLS,
    )
    const notes = [...panelOf(host, 'registers').querySelectorAll('.rxm-note')].map((n) => n.textContent)
    expect(notes).toContain('+69 more locals')
    expect(notes).toContain('+16 more arguments')
  })
})

describe('the call stack', () => {
  it('lists the frames top first, each its function, its return pc and its saved locals, with a count', () => {
    const { host, pane } = mount(FACT3)
    pane.render(
      frameOf({
        depth: 2,
        frames: [
          { ret_pc: 14, saved: [valueWord('2'), valueWord('0')], saved_len: 2 },
          { ret_pc: 20, saved: [valueWord('3')], saved_len: 1 },
        ],
      }),
      CONTROLS,
    )
    expect(panelOf(host, 'stack').querySelector('.panel-note')?.textContent).toBe('2 frames')
    expect(lines(host, '.rxm-stack')).toEqual(['fact.0 → pc14 r0 2 · r1 0', 'fact.0 → pc20 r0 3'])
  })

  it('says how many frames are past the window, and when the run is inside no call', () => {
    const { host, pane } = mount(FACT3)
    pane.render(frameOf({ depth: 12, frames: [{ ret_pc: 14, saved: [], saved_len: 0 }] }), CONTROLS)
    expect(lines(host, '.rxm-stack').at(-1)).toBe('+11 more')
    pane.render(frameOf({ depth: 0 }), CONTROLS)
    expect(lines(host, '.rxm-stack')).toEqual(['not inside a call'])
    expect(panelOf(host, 'stack').querySelector('.panel-note')?.textContent).toBe('0 frames')
  })
})

describe('the heap', () => {
  it('lists the cells newest first with the list registers that name them, then the boxes, with a count', () => {
    const { host, pane } = mount(FACT3)
    pane.render(
      frameOf({
        locals: [listWord('3'), boxWord('1')],
        written: [true, true],
        heap_len: 3,
        cells: [
          { cell: 3, head: valueWord('1'), tail: listWord('2') },
          { cell: 2, head: valueWord('2'), tail: listWord('0') },
        ],
        box_len: 1,
        boxes: [{ handle: 1, content: valueWord('7') }],
      }),
      CONTROLS,
    )
    expect(panelOf(host, 'heap').querySelector('.panel-note')?.textContent).toBe('3 cells · 1 box')
    expect(lines(host, '.rxm-heap')).toEqual(['#3 1 → #2 ← r0', '#2 2 → nil', '+1 older', 'box #1 7 ← r1'])
  })

  it('says when it is empty', () => {
    const { host, pane } = mount(FACT3)
    pane.render(frameOf(), CONTROLS)
    expect(lines(host, '.rxm-heap')).toEqual(['empty'])
  })
})

describe('the panels', () => {
  it('share the view: the listing two shares, the registers and call stack one side by side, the heap one', () => {
    const { host, pane } = mount(FACT3)
    pane.render(frameOf(), CONTROLS)
    const h = (name: string) => panelOf(host, name).getBoundingClientRect()
    expect(h('listing').height / h('heap').height).toBeCloseTo(2, 0)
    expect(h('registers').top).toBe(h('stack').top)
    expect(h('registers').height).toBe(h('heap').height)
  })

  it('stack the registers and the call stack when the view is too narrow for both', () => {
    const { host, pane } = mount(FACT3, inertEvents(), 900, 400)
    pane.render(frameOf(), CONTROLS)
    expect(panelOf(host, 'stack').getBoundingClientRect().top).toBeGreaterThan(
      panelOf(host, 'registers').getBoundingClientRect().top,
    )
  })

  it('report each toggle by name, and open as stored', async () => {
    const panelEvent = vi.fn()
    const host = document.createElement('section')
    host.className = 'pane'
    host.dataset.kind = 'rxm'
    host.style.height = '900px'
    document.body.append(host)
    new RxmPane(host, inertEvents({ panel: panelEvent }), { heap: false })
    expect(panelOf(host, 'heap').dataset.open).toBe('false')
    expect(panelOf(host, 'listing').dataset.open).toBe('true')
    await userEvent.click(panelOf(host, 'registers').querySelector('.panel-toggle') as HTMLElement)
    expect(panelEvent).toHaveBeenCalledExactlyOnceWith('registers', false)
  })
})

describe('a closed machine panel', () => {
  it('shrinks to its header and keeps its column, the open call stack beside it keeping its own', () => {
    const { host, pane } = mount(FACT3, inertEvents(), 900, 800, { registers: false })
    pane.render(frameOf(), CONTROLS)
    const registersPanel = panelOf(host, 'registers')
    const stackPanel = panelOf(host, 'stack')
    // Precondition: registers closed, call stack open.
    expect(registersPanel.dataset.open).toBe('false')
    expect(stackPanel.dataset.open).toBe('true')
    const machine = registersPanel.parentElement as HTMLElement
    const header = registersPanel.querySelector('.panel-header') as HTMLElement
    expect(registersPanel.getBoundingClientRect().height).toBe(header.getBoundingClientRect().height)
    // EACH KEEPS ITS COLUMN, CLOSED OR OPEN (the machine panels row design §5.2): half the row less half the gap.
    const column = (machine.getBoundingClientRect().width - Number.parseFloat(getComputedStyle(machine).columnGap)) / 2
    expect(registersPanel.getBoundingClientRect().width).toBeCloseTo(column, 0)
    expect(stackPanel.getBoundingClientRect().width).toBeCloseTo(column, 0)
  })

  it('leaves the machine row no taller than the two headers when both panels are closed, and grows the listing', () => {
    const { host: openHost, pane: openPane } = mount(FACT3)
    openPane.render(frameOf(), CONTROLS)
    const openListingHeight = panelOf(openHost, 'listing').getBoundingClientRect().height

    const { host, pane } = mount(FACT3, inertEvents(), 900, 800, { registers: false, stack: false })
    pane.render(frameOf(), CONTROLS)
    const registersPanel = panelOf(host, 'registers')
    const stackPanel = panelOf(host, 'stack')
    // Precondition: both machine panels closed.
    expect(registersPanel.dataset.open).toBe('false')
    expect(stackPanel.dataset.open).toBe('false')
    const machine = registersPanel.parentElement as HTMLElement
    const headerHeights = [registersPanel, stackPanel].map(
      (p) => (p.querySelector('.panel-header') as HTMLElement).getBoundingClientRect().height,
    )
    expect(machine.getBoundingClientRect().height).toBeLessThanOrEqual(Math.max(...headerHeights) + 1)
    // EACH CLOSED PANEL KEEPS ITS COLUMN (the machine panels row design §5.2): half the row less half the gap.
    const column = (machine.getBoundingClientRect().width - Number.parseFloat(getComputedStyle(machine).columnGap)) / 2
    expect(registersPanel.getBoundingClientRect().width).toBeCloseTo(column, 0)
    expect(stackPanel.getBoundingClientRect().width).toBeCloseTo(column, 0)
    expect(panelOf(host, 'listing').getBoundingClientRect().height).toBeGreaterThan(openListingHeight)
  })

  it('restores the side-by-side split on re-opening', async () => {
    const { host, pane } = mount(FACT3, inertEvents(), 900, 800, { registers: false })
    pane.render(frameOf(), CONTROLS)
    const registersPanel = panelOf(host, 'registers')
    // Precondition: registers starts closed.
    expect(registersPanel.dataset.open).toBe('false')
    await userEvent.click(registersPanel.querySelector('.panel-toggle') as HTMLElement)
    expect(registersPanel.dataset.open).toBe('true')
    const stackPanel = panelOf(host, 'stack')
    expect(registersPanel.getBoundingClientRect().top).toBe(stackPanel.getBoundingClientRect().top)
    expect(registersPanel.getBoundingClientRect().height).toBe(stackPanel.getBoundingClientRect().height)
  })
})

describe('at the width of a real view', () => {
  it('lays out at 1280 by 800 without a horizontal scroll', async () => {
    await page.viewport(1280, 800)
    const { host, pane } = mount(FACT3, inertEvents(), 780, 620)
    pane.render(
      frameOf({ depth: 1, locals: [valueWord('1'), valueWord('2')], written: [true, false], pc: 4, next: 4 }),
      CONTROLS,
    )
    expect(host.scrollWidth).toBeLessThanOrEqual(host.clientWidth)
  })
})
