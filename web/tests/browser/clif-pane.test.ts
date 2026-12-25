import { computeAccessibleName } from 'dom-accessibility-api'
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import init, { compile } from '../../../pkg/redextape_wasm.js'
import initClif, { ClifSession } from '../../../pkg-clif/redextape_clif_wasm.js'
import { ClifPane } from '../../src/clif-pane'
import { DEFAULT_ENCODING, EXAMPLES } from '../../src/examples'
import type { ClifCompiled, ClifLoad } from '../../src/protocol'
import { ROW_HEIGHT } from '../../src/state-table'
import type { ClifAt, ClifListing, ClifState } from '../../src/types'
import { controlState, fixtureHost, paneEvents, until } from './harness'

/**
 * The CLIF view on its own (CLIF view design §4, *Listing* and *Loading and failure*): a host built by hand, the pane's
 * events stubbed, and `fact.rxt`'s listing from a real `ClifSession`. `clif-app.test.ts` drives the same view from a
 * real compile.
 */

let listing: ClifListing

beforeAll(async () => {
  await page.viewport(1280, 1000)
  await init()
  await initClif()
  const fact = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''
  const { session } = compile(fact, DEFAULT_ENCODING) as { session: { clifInput(): unknown; free(): void } | null }
  if (session === null) throw new Error('fact.rxt compiled to no session')
  const clif = new ClifSession(session.clifInput(), 'as-built')
  listing = clif.listing() as ClifListing
  clif.free()
  session.free()
})

afterEach(() => {
  document.body.innerHTML = ''
})

/**
 * A CLIF view in an 800 px tall host whose load stands at `load`, showing `program`; `retry` is its spy, and `loaded`
 * moves the load to another state and draws the view, as the page's `clif-load` does.
 */
function mount(load: ClifLoad, program: ClifCompiled | null) {
  const host = fixtureHost('clif-pane-fixture')
  host.dataset.kind = 'clif'
  host.style.height = '800px'
  const retry = vi.fn()
  let state = load
  const pane = new ClifPane(host, { ...paneEvents(), clifLoad: { state: () => state, retry } }, {}, {})
  pane.setProgram(program)
  pane.render(null, controlState(false, ''))
  const loaded = (next: ClifLoad) => {
    state = next
    pane.render(null, controlState(false, ''))
  }
  return { host, pane, retry, loaded }
}

const notice = (host: HTMLElement) => host.querySelector<HTMLElement>('p.clif-notice')
/** The notice's sentence, without the label of the button after it. */
const sentence = (host: HTMLElement) => notice(host)?.firstChild?.textContent ?? ''
const listingPanel = (host: HTMLElement) =>
  host.querySelector<HTMLElement>('.panel[data-panel="listing"]') as HTMLElement

/** Whether `el` draws a box of its own inside the listing panel's. */
function drawnInListing(host: HTMLElement, el: HTMLElement | null): boolean {
  if (el === null) return false
  const box = el.getBoundingClientRect()
  const panel = listingPanel(host).getBoundingClientRect()
  return (
    box.width > 0 &&
    box.height > 0 &&
    box.left >= panel.left &&
    box.right <= panel.right &&
    box.top >= panel.top &&
    box.bottom <= panel.bottom
  )
}

describe('the CLIF view without a listing', () => {
  it('says it is loading while the package loads', () => {
    const { host } = mount('loading', null)
    expect(sentence(host)).toBe('Loading clif…')
    expect(notice(host)?.getAttribute('role')).toBe('status')
    expect(drawnInListing(host, notice(host))).toBe(true)
    expect(host.querySelector('button.clif-retry')).toBeNull()
  })

  it('says the load failed, and Retry asks for it again', async () => {
    const { host, retry, loaded } = mount('failed', null)
    expect(sentence(host)).toBe('clif could not be loaded.')
    expect(drawnInListing(host, notice(host))).toBe(true)
    const button = host.querySelector<HTMLButtonElement>('button.clif-retry')
    expect(button?.textContent).toBe('Retry')
    expect(computeAccessibleName(button as HTMLButtonElement)).toBe('Retry loading clif')
    expect(button?.title).toBe('Retry loading clif')
    expect(drawnInListing(host, button)).toBe(true)
    await userEvent.click(button as HTMLButtonElement)
    expect(retry).toHaveBeenCalledTimes(1)

    // THE RETRY GOES WITH ITS NOTICE, AND HANDS ITS FOCUS TO THE LISTING'S TOGGLE rather than leaving it nowhere.
    expect(document.activeElement, 'precondition: the press focused Retry').toBe(button)
    loaded('loading')
    expect(sentence(host)).toBe('Loading clif…')
    expect(host.querySelector('button.clif-retry')).toBeNull()
    expect(document.activeElement).toBe(listingPanel(host).querySelector('.panel-toggle'))
  })

  it('names its Retry for what it loads', () => {
    const { host } = mount('failed', null)
    const button = host.querySelector<HTMLButtonElement>('button.clif-retry') as HTMLButtonElement
    expect(button.textContent).toBe('Retry')
    const box = button.getBoundingClientRect()
    expect(box.width > 0 && box.height > 0 && getComputedStyle(button).visibility === 'visible').toBe(true)
    expect(computeAccessibleName(button)).toBe('Retry loading clif')
    expect(button.title, 'the tooltip is the name').toBe(computeAccessibleName(button))
  })

  it('says why a program has no CLIF', () => {
    const { host } = mount('ready', { error: 'x' })
    expect(sentence(host)).toBe('No clif for this program: x')
    expect(drawnInListing(host, notice(host))).toBe(true)
  })
})

describe('the CLIF view with a listing', () => {
  it('shows the listing once it arrives, and no notice, a function header as Cranelift prints it', () => {
    const { host, pane } = mount('ready', null)
    expect(sentence(host), 'precondition: a notice before the listing').toBe('Loading clif…')
    pane.setProgram({ listing, level: 'as-built' })
    pane.render(null, controlState(false, ''))
    expect(notice(host)).toBeNull()
    const first = host.querySelector<HTMLElement>('.clif-row[aria-rowindex="1"] .clif-cell')
    // COMPACT, THE DEFAULT: the gutter's 6 columns, the pc column and the space after it, before the line.
    expect(first?.textContent).toBe(`${' '.repeat(6)}function u0:15(i64) -> i64 system_v {`)
  })
})

describe('the CLIF listing’s names', () => {
  it('holds an instruction’s pc in the one element its marks are drawn on, and none where it has no pc', async () => {
    const insts = listing.rows.flatMap((r, i) => (r.kind === 'Inst' && r.pc !== null ? [i] : []))
    const [bare, named] = insts
    if (bare === undefined || named === undefined) throw new Error('a listing with no two instructions')
    const rows = listing.rows.map((r, i) => (i === bare ? { ...r, pc: null } : r))
    const { host } = mount('ready', { listing: { ...listing, rows }, level: 'as-built' })
    const columnOf = (row: number) =>
      host.querySelector<HTMLElement>(`.clif-row[aria-rowindex="${row + 1}"] .rxm-pc`) as HTMLElement
    const box = host.querySelector<HTMLElement>('.clif-listing') as HTMLElement
    box.scrollTop = bare * ROW_HEIGHT
    await until(() => columnOf(bare) !== null && columnOf(named) !== null, 'both rows to draw')
    expect([...columnOf(named).children].map((e) => [e.className, e.textContent])).toEqual([
      ['row-name', `pc${listing.rows[named]?.pc}`],
    ])
    expect(columnOf(bare).children).toHaveLength(0)
    expect(columnOf(bare).textContent).toBe('')
    expect(host.querySelectorAll('.is-label .row-name')).toHaveLength(0)
  })
})

describe('the CLIF listing’s colours', () => {
  it('colours every row as the other listings, its labels too, one span to a line that loses nothing', async () => {
    const { host } = mount('ready', { listing, level: 'as-built' })
    // EVERY COLOUR APART, so no check passes because two palette colours agree: in every built-in palette the name
    // colour is the text colour, and in the default one the punctuation grey is the dim text's.
    const apart = ['--fg-dim', '--tok-ident', '--tok-punct', '--tok-operator', '--tok-nat', '--tok-keyword']
    for (const [i, name] of apart.entries()) host.style.setProperty(name, `rgb(${i + 1}, ${i + 1}, ${i + 1})`)
    const box = host.querySelector<HTMLElement>('.clif-listing') as HTMLElement
    /** The colour `var(name)` draws in the listing, read off a probe there. */
    const colour = (name: string) => {
      const probe = document.createElement('span')
      probe.style.color = `var(${name})`
      box.append(probe)
      const c = getComputedStyle(probe).color
      probe.remove()
      return c
    }
    expect(new Set(apart.map(colour)).size, 'precondition: the colours apart').toBe(apart.length)
    /** The cell of the listing's row that reads `text`, scrolled into view and drawn. */
    const cellOf = async (text: string) => {
      const row = listing.rows.findIndex((r) => r.text === text)
      expect(row, `precondition: the listing has a row ${text}`).toBeGreaterThanOrEqual(0)
      box.scrollTop = row * ROW_HEIGHT
      const cell = () => host.querySelector<HTMLElement>(`.clif-row[aria-rowindex="${row + 1}"] .clif-cell`)
      await until(() => cell() !== null, `row ${row} to draw`)
      const c = cell() as HTMLElement
      const r = listing.rows[row]
      // AN INST CELL IS ITS PC COLUMN AND ONE SPAN, ANY OTHER ONE SPAN, after the spaces its layout puts first.
      const spans = [...c.children].map((e) => e.className)
      expect(spans, `${text}: one span to a line`).toEqual(r?.kind === 'Inst' ? ['rxm-pc', 'clif-line'] : ['clif-line'])
      expect(c.querySelector('.clif-line')?.textContent, `${text}: the line, all of it`).toBe(text)
      return c
    }
    /** The token of `kind` in `cell` that reads `text`. */
    const token = (cell: HTMLElement, kind: string, text: string) => {
      const t = [...cell.querySelectorAll<HTMLElement>(`.listing-tok-${kind}`)].find((e) => e.textContent === text)
      expect(t, `a ${kind} token ${text}`).toBeDefined()
      return t as HTMLElement
    }
    const drawn = (t: HTMLElement) => getComputedStyle(t)

    const fn = await cellOf('function u0:15(i64) -> i64 system_v {')
    expect(drawn(token(fn, 'sym', 'u0:15')).color).toBe(colour('--tok-ident'))
    expect(drawn(token(fn, 'sym', 'u0:15')).fontWeight).toBe('600')
    expect(drawn(token(fn, 'punct', '->')).color).toBe(colour('--tok-punct'))
    expect(drawn(fn).color, "the label's plain words dim").toBe(colour('--fg-dim'))
    expect(drawn(fn.querySelector('.clif-line') as HTMLElement).color, 'its line dim too').toBe(colour('--fg-dim'))
    expect(Number(drawn(fn).fontWeight), 'a function row bold').toBeGreaterThanOrEqual(600)

    const decl = await cellOf('fn0 = u0:0 sig0')
    expect(drawn(token(decl, 'sym', 'fn0')).color).toBe(colour('--tok-ident'))
    expect(drawn(token(decl, 'sym', 'sig0')).fontWeight).toBe('600')
    expect(drawn(token(decl, 'punct', '=')).color).toBe(colour('--tok-punct'))
    expect(drawn(decl).color, "a declaration's plain words dim").toBe(colour('--fg-dim'))

    const block = await cellOf('block0(v0: i64):')
    expect(drawn(token(block, 'sym', 'block0')).color).toBe(colour('--tok-ident'))
    expect(drawn(token(block, 'reg', 'v0')).color).toBe(colour('--tok-operator'))
    expect(drawn(block).color, "a block's `i64` dim").toBe(colour('--fg-dim'))
    expect(Number(drawn(block).fontWeight), 'a block row bold').toBeGreaterThanOrEqual(600)

    const iconst = await cellOf('v4 = iconst.i64 4')
    const opcode = token(iconst, 'mnemonic', 'iconst.i64')
    expect(drawn(opcode).color, 'the opcode coloured whole, its type with it').toBe(colour('--tok-keyword'))
    expect(Number(drawn(opcode).fontWeight)).toBeGreaterThanOrEqual(600)
    expect(drawn(token(iconst, 'imm', '4')).color).toBe(colour('--tok-nat'))
    expect(drawn(token(iconst, 'reg', 'v4')).color).toBe(colour('--tok-operator'))

    const call = await cellOf('v8 = call fn16(v0, v7)  ; v7 = 4')
    expect(drawn(token(call, 'sym', 'fn16')).color).toBe(colour('--tok-ident'))
    expect(drawn(token(call, 'sym', 'fn16')).fontWeight).toBe('600')
    expect(drawn(token(call, 'punct', '(')).color).toBe(colour('--tok-punct'))
    expect(drawn(token(call, 'comment', '; v7 = 4')).color).toBe(colour('--fg-dim'))
    const tokens = [...call.querySelectorAll('[class^="listing-tok-"]')].map((t) => t.textContent)
    expect(tokens, 'every part of an instruction coloured').toEqual([
      'v8',
      '=',
      'call',
      'fn16',
      '(',
      'v0',
      ',',
      'v7',
      ')',
      '; v7 = 4',
    ])

    const brif = await cellOf('brif v6, block6, block7')
    const target = token(brif, 'sym', 'block6')
    expect(drawn(target).color, 'a branch target a block, not a value').toBe(colour('--tok-ident'))
    expect(drawn(target).fontWeight).toBe('600')

    const alias = await cellOf('v5 -> v4')
    expect(drawn(token(alias, 'reg', 'v5')).color).toBe(colour('--tok-operator'))
    expect(drawn(alias).color, 'an alias row dim').toBe(colour('--fg-dim'))
  })
})

/** A frame at `step`, standing at `at`, with `next` about to run there or `null` once the run has ended. */
const frameAt = (step: number, at: ClifAt, next: ClifAt | null): ClifState => ({
  step,
  at,
  next,
  pc: null,
  values: [],
  values_len: 0,
  returned: null,
  depth: 1,
  frames: [],
  heap_len: 0,
  result: null,
  cells: [],
  box_len: 0,
  boxes: [],
})

/** Whether listing row `row` is drawn inside the listing's box, where the user sees it. */
function rowInView(host: HTMLElement, row: number): boolean {
  const el = host.querySelector<HTMLElement>(`.clif-row[aria-rowindex="${row + 1}"]`)
  if (el === null) return false
  const r = el.getBoundingClientRect()
  const box = (listingPanel(host).querySelector('.clif-listing') as HTMLElement).getBoundingClientRect()
  return r.top >= box.top - 0.5 && r.bottom <= box.bottom + 0.5
}

describe("the CLIF listing at the run's end", () => {
  it('scrolls the instruction the run ended at into view, marking nothing as running next', () => {
    const { host, pane } = mount('ready', { listing, level: 'as-built' })
    const insts = listing.rows.flatMap((r, i) => (r.kind === 'Inst' && r.at !== null ? [{ at: r.at, row: i }] : []))
    const first = insts[0]
    const last = insts.at(-1)
    if (first === undefined || last === undefined) throw new Error('a listing with no instruction')
    const controls = controlState(true, 'step 0 of 9')
    pane.render(frameAt(0, first.at, first.at), controls)
    expect(rowInView(host, first.row), 'precondition: step 0 follows its first instruction').toBe(true)
    expect(rowInView(host, last.row), 'precondition: the last instruction out of view at step 0').toBe(false)
    pane.render(frameAt(9, last.at, null), controls)
    expect(rowInView(host, last.row), 'the instruction the run ended at in view').toBe(true)
    expect(host.querySelector('.clif-row.is-next')).toBeNull()
    expect(host.querySelector('.clif-row[aria-current]')).toBeNull()
  })
})
