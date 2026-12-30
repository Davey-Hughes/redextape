import { describe, expect, it } from 'vitest'
import type { ClifPane } from '../../src/clif-pane'
import { pcColumn } from '../../src/clif-view'
import type { LlvmPane } from '../../src/llvm-pane'
import { type HeapView, heapPanel } from '../../src/machine-panels'
import type { RxmPane } from '../../src/rxm-pane'
import type { ClifAt } from '../../src/types'
import { llvmFrame } from '../node/llvm-frames'
import { FACT3 } from '../node/rxm-fixtures'
import { controlState, frames, hearLoops } from './harness'
import {
  arrangement,
  type Counts,
  factClif,
  factLlvm,
  LLVM_VIEW,
  loadViews,
  MACHINE_VIEWS,
  type MachineView,
  type Mounted,
  mount,
  resize,
  VIEWS,
  type View,
  whole,
} from './machine-views'

/**
 * THE ROOM THE MACHINE PANELS KEEP (the squeezed values design), in an rxm, a clif and an llvm view built by hand. Each
 * track of the rxm registers is at least as wide as the widest row the run has drawn since the view was told of its
 * program, each of the llvm values as wide as the least of a few rooms that holds it, and each of the clif values as
 * wide as a 20-digit word's row from the first step, so a value reads whole wherever the panel is as wide as its row,
 * and is cut, with the tooltip `cut-text.ts` gives it, only where the panel is narrower. A frame or a heap line too
 * long for its panel goes on below, indented, and a heap line keeps the lines its longest text took, as a clif frame
 * keeps its pc as wide as the listing's widest. The room only grows: a step back to shorter texts or a frame of none
 * moves nothing, and only a new program or listing forgets it. `result-app.test.ts` holds fact(12)'s `rr` in the app.
 */

loadViews()

hearLoops(() => {
  document.body.innerHTML = ''
})

/** fact(12)'s result, nine digits: a row of it with a short name needs every character of the grid's least track. */
const NINE = '479001600'
/** The largest word, 20 digits. */
const LONG = '18446744073709551615'
/** How wide a view the line cases use: narrow enough that a frame or a heap line holding `LONG` takes more than one. */
const LINES = 90

/** A frame of twelve values or locals, each a short word. */
const SHORT: Counts = { depth: 1, cells: 1, boxes: 0, rows: { stack: 0, values: 12 } }
/** The same frame with `NINE` in value 0. */
const ONE_NINE: Counts = { ...SHORT, words: (i) => (i === 0 ? NINE : String(i)) }
/** The same frame with `LONG` in value 0. */
const ONE_LONG: Counts = { ...SHORT, words: (i) => (i === 0 ? LONG : String(i)) }

/** The name of value `i`'s row: a local's in rxm, a value's in clif. */
const nameOf = (view: View, i: number) => (view.kind === 'rxm' ? `r${i}` : `v${i}`)

const list = (host: HTMLElement) => host.querySelector('.rxm-register-list') as HTMLElement
/** The values panel's body, which holds the grid and its room. */
const body = (host: HTMLElement) => host.querySelector('.rxm-registers') as HTMLElement
const rows = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('.rxm-register')]
/** How many tracks the grid has. */
const tracks = (host: HTMLElement) => getComputedStyle(list(host)).gridTemplateColumns.split(' ').length

/** The word of value `i`. */
function value(host: HTMLElement, view: View, i: number): HTMLElement {
  const row = rows(host).find((r) => r.querySelector('dt')?.textContent === nameOf(view, i))
  if (row === undefined) throw new Error(`no row reads ${nameOf(view, i)}`)
  return row.querySelector('dd') as HTMLElement
}

/** How wide `dd`'s row is with its word whole: its padding, its name, the gap and the whole word. */
function rowNeeds(dd: HTMLElement): number {
  const row = dd.parentElement as HTMLElement
  return row.getBoundingClientRect().width - dd.getBoundingClientRect().width + dd.scrollWidth
}

/** Where each row is, by its name, to the pixel. */
const places = (host: HTMLElement) =>
  Object.fromEntries(
    rows(host).map((r) => {
      const b = r.getBoundingClientRect()
      return [r.querySelector('dt')?.textContent ?? '', `${Math.round(b.left)},${Math.round(b.top)}`]
    }),
  )

/** What `read` answers with the grid's room taken away, its least track alone. */
function withoutRoom<T>(host: HTMLElement, read: () => T): T {
  const kept = body(host).style.getPropertyValue('--values-room')
  body(host).style.removeProperty('--values-room')
  try {
    return read()
  } finally {
    body(host).style.setProperty('--values-room', kept)
  }
}

/**
 * The first width from `from` px up, a step of `by`, at which the room `ONE_NINE` keeps draws fewer tracks than
 * `SHORT`'s: where value 0 moves the cells. Each width mounts a view of its own and draws `SHORT` and then `ONE_NINE`,
 * as the cases do, so the width found does not rest on `forget`, which a case of its own holds.
 */
async function widthWhereRoomMoves(view: View, from: number, by: number): Promise<number> {
  for (let w = from; w < view.wide + 300; w += by) {
    const { host, draw } = mount(view, w)
    try {
      await frames()
      draw(SHORT)
      const before = tracks(host)
      draw(ONE_NINE)
      if (tracks(host) < before) return w
    } finally {
      host.remove()
    }
  }
  throw new Error('precondition: no width at which value 0 moves the cells')
}

/** Tell the view of its program again, as a recompile does, which forgets the room. */
function forget(view: MachineView, pane: Mounted['pane']): void {
  if (view.kind === 'rxm') (pane as RxmPane).setProgram(FACT3)
  else if (view.kind === 'llvm') (pane as LlvmPane).setProgram({ program: factLlvm() })
  else (pane as ClifPane).setProgram({ listing: factClif(), level: 'as-built' })
}

describe.each(VIEWS)('the room of the $kind view’s values', (view) => {
  it('draws a value whole wherever the panel fits its row, and cuts it only where the panel is narrower', async () => {
    const { host, draw } = mount(view, 100)
    draw(ONE_NINE)
    await frames()
    const cutBefore: number[] = []
    const narrower: number[] = []
    for (let w = 100; w <= view.wide + 300; w += 10) {
      await resize(host, w)
      const dd = value(host, view, 0)
      expect(dd.firstChild?.textContent, 'precondition: value 0 reads the nine digits').toBe(NINE)
      const needs = rowNeeds(dd)
      const room = list(host).clientWidth
      if (room >= needs + 1) expect(whole(dd), `at ${w} px, value 0, its row ${needs} px in ${room}`).toBe(true)
      else if (room < needs - 1) {
        narrower.push(w)
        expect(whole(dd), `at ${w} px, value 0, its row ${needs} px in ${room}`).toBe(false)
      }
      expect(body(host).scrollWidth, `at ${w} px, the panel scrolls sideways`).toBeLessThanOrEqual(
        body(host).clientWidth,
      )
      if (room >= needs + 1 && !withoutRoom(host, () => whole(dd))) cutBefore.push(w)
    }
    expect(
      cutBefore.length,
      'precondition: widths at which the least track alone would cut a row with room for it',
    ).toBeGreaterThan(0)
    expect(narrower.length, 'precondition: widths at which the panel is narrower than the row').toBeGreaterThan(0)
  })
})

describe("the room of the rxm view's registers", () => {
  const view = VIEWS[0]

  it('moves no cell at a step back to shorter values, at an empty frame, or at the longer value again', async () => {
    const width = await widthWhereRoomMoves(view, 200, 10)
    const { host, pane, draw } = mount(view, width)
    draw(SHORT)
    await frames()
    const before = tracks(host)
    draw(ONE_NINE)
    await frames()
    const grown = tracks(host)
    expect(grown, `precondition: at ${width} px value 0 widens the tracks`).toBeLessThan(before)
    const at = places(host)
    draw(SHORT)
    await frames()
    expect(tracks(host), 'the tracks, a step back').toBe(grown)
    expect(places(host), 'the cells, a step back').toEqual(at)
    pane.render(null, controlState(true, 'step 0 of 55'))
    await frames()
    draw(SHORT)
    await frames()
    expect(places(host), 'the cells, after a frame of none').toEqual(at)
    draw(ONE_NINE)
    await frames()
    expect(places(host), 'the cells, the longer value again').toEqual(at)
  })

  it('leaves the result’s row out of the room, as it spans every track', async () => {
    const width = await widthWhereRoomMoves(view, 200, 10)
    const { host, draw } = mount(view, width)
    draw(SHORT)
    await frames()
    const before = tracks(host)
    draw({ ...SHORT, result: NINE })
    await frames()
    expect(tracks(host), 'the tracks, the result drawn').toBe(before)
  })

  it('forgets the room when the view is told of its program again', async () => {
    const width = await widthWhereRoomMoves(view, 200, 10)
    const { host, pane, draw } = mount(view, width)
    draw(SHORT)
    await frames()
    const before = tracks(host)
    draw(ONE_NINE)
    await frames()
    expect(tracks(host), 'precondition: value 0 widens the tracks').toBeLessThan(before)
    forget(view, pane)
    draw(SHORT)
    await frames()
    expect(tracks(host), 'the tracks, a new program drawn').toBe(before)
  })
})

describe("the room of the clif view's values", () => {
  const view = VIEWS[1]

  it("keeps a 20-digit word's room from the first step, and no cell moves for one or at a new listing", async () => {
    const roomMoves: number[] = []
    for (let w = 100; w <= view.wide + 300; w += 20) {
      // A VIEW OF ITS OWN AT EACH WIDTH, so its first frame of values is the run's first step.
      const { host, pane, draw } = mount(view, w)
      await frames()
      draw(SHORT)
      const at = places(host)
      if (withoutRoom(host, () => tracks(host)) > tracks(host)) roomMoves.push(w)
      for (const [when, c] of [
        ['nine digits', ONE_NINE],
        ['20 digits', ONE_LONG],
        ['a step back', SHORT],
      ] as const) {
        draw(c)
        expect(places(host), `at ${w} px, the cells, ${when}`).toEqual(at)
      }
      forget(view, pane)
      draw(SHORT)
      expect(places(host), `at ${w} px, the cells, a new listing`).toEqual(at)
      host.remove()
    }
    expect(roomMoves.length, 'precondition: widths at which the least track alone draws more tracks').toBeGreaterThan(0)
  })

  it("holds a 20-digit word and a register after it whole in the row's least wide width", async () => {
    const { host, draw } = mount(view, view.wide)
    draw({ ...ONE_LONG, regs: ['rr'] })
    await frames()
    expect(arrangement(host), 'precondition: the row is wide').toBe('wide')
    const dd = value(host, view, 0)
    expect(dd.textContent, 'precondition: the word and the register').toBe(`${LONG} rr`)
    expect(whole(dd), 'the word and the register').toBe(true)
  })
})

/**
 * The boxes of `el`'s text, each text node's alone: a Range over an element would give its child elements' boxes too,
 * and an inline block's, a clif frame's pc, stands on its line from another top than the text's.
 */
function textBoxes(el: HTMLElement): DOMRect[] {
  const boxes: DOMRect[] = []
  const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    const range = document.createRange()
    range.selectNodeContents(node)
    boxes.push(...range.getClientRects())
  }
  return boxes
}

/** The left edge of each line `el`'s text is drawn on, top first. */
function lineStarts(el: HTMLElement): number[] {
  const starts = new Map<number, number>()
  for (const r of textBoxes(el)) {
    if (r.width === 0) continue
    const top = Math.round(r.top)
    starts.set(top, Math.min(starts.get(top) ?? r.left, r.left))
  }
  return [...starts.entries()].sort(([a], [b]) => a - b).map(([, left]) => left)
}

/** How many px `n` ch is in `el`'s font. */
function chIn(el: HTMLElement, n: number): number {
  const probe = document.createElement('span')
  probe.style.cssText = `display: inline-block; width: ${n}ch`
  el.append(probe)
  const width = probe.getBoundingClientRect().width
  probe.remove()
  return width
}

/** The first heap line, and its text. */
const heapLine = (host: HTMLElement) => host.querySelector('.rxm-cell-line') as HTMLElement
const heapText = (host: HTMLElement) => heapLine(host).querySelector('.rxm-line') as HTMLElement

/** A frame with one heap cell, which the first `refs` values or locals hold and its line names. */
const named = (refs: number): Counts => ({
  depth: 1,
  cells: 1,
  boxes: 0,
  rows: { stack: 0, values: 4 },
  lines: 1,
  refs,
})

/**
 * The first width from `from` px up, a step of `by`, at which the heap line four values name is taller than the one
 * none does. Each width mounts a view of its own and draws the line none names and then the one four do, as the case
 * does, so the width found does not rest on `forget`, which the case holds.
 */
async function widthWhereNamesWrap(view: MachineView, from: number, by: number): Promise<number> {
  for (let w = from; w < view.wide + 300; w += by) {
    const { host, draw } = mount(view, w)
    try {
      await frames()
      draw(named(0))
      const none = heapLine(host).getBoundingClientRect().height
      draw(named(4))
      if (heapLine(host).getBoundingClientRect().height > none + 1) return w
    } finally {
      host.remove()
    }
  }
  throw new Error('precondition: no width at which the names take the heap line onto another line')
}

describe.each(MACHINE_VIEWS)('the lines of the $kind view’s call stack and heap', (view) => {
  it('go on below where the panel is too narrow, indented, with nothing cut', async () => {
    const { host, draw } = mount(view, LINES)
    draw({ depth: 2, cells: 1, boxes: 0, rows: { stack: 2, values: 0 }, lines: 1, words: () => LONG, saved: LONG })
    await frames()
    const frame = host.querySelector('.rxm-frame') as HTMLElement
    for (const [name, box, text] of [
      ['the frame', frame, frame],
      ['the heap line', heapLine(host), heapText(host)],
    ] as const) {
      const starts = lineStarts(text)
      expect(starts.length, `precondition: ${name} over more than one line`).toBeGreaterThan(1)
      expect(whole(box), `${name}, cut`).toBe(true)
      expect(box.scrollWidth, `${name}, past its box`).toBeLessThanOrEqual(box.clientWidth)
      const indent = chIn(text, 2)
      for (const [i, left] of starts.slice(1).entries())
        expect(left - (starts[0] ?? 0), `${name}'s line ${i + 2}, in from its first`).toBeCloseTo(indent, 0)
    }
    if (view.kind === 'rxm') expect(frame.textContent?.endsWith(LONG), 'the frame ends with its saved word').toBe(true)
    expect(heapText(host).textContent, 'the heap line holds its head').toContain(LONG)
  })

  it('keep a heap line as tall as its longest text, when fewer values name its cell, until a new program', async () => {
    const width = await widthWhereNamesWrap(view, 120, 10)
    const { host, pane, draw } = mount(view, width)
    draw(named(0))
    await frames()
    const one = heapLine(host).getBoundingClientRect().height
    draw(named(4))
    await frames()
    const more = heapLine(host).getBoundingClientRect().height
    expect(more, `precondition: at ${width} px the names take the line onto another`).toBeGreaterThan(one + 1)
    draw(named(0))
    await frames()
    expect(heapText(host).textContent?.includes('←'), 'precondition: no value names the cell').toBe(false)
    expect(heapLine(host).getBoundingClientRect().height, 'the line, fewer names').toBeCloseTo(more, 0)
    expect(whole(heapLine(host)), 'the line, whole').toBe(true)
    forget(view, pane)
    draw(named(0))
    await frames()
    expect(heapLine(host).getBoundingClientRect().height, 'the line, a new program').toBeCloseTo(one, 0)
  })
})

/**
 * Two instructions of one function of `fact.rxt`'s listing whose pc labels differ in length, the shorter first, each
 * with its label.
 */
function twoLabels(): readonly [ClifAt, string, ClifAt, string] {
  const l = factClif()
  for (const [k, f] of l.functions.entries()) {
    const end = l.functions[k + 1]?.first_row ?? l.rows.length
    const insts = l.rows
      .slice(f.first_row, end)
      .flatMap((r) => (r.kind === 'Inst' && r.at !== null ? [{ at: r.at, label: pcColumn(r.pc) }] : []))
      .sort((a, b) => a.label.length - b.label.length)
    const [first, last] = [insts[0], insts[insts.length - 1]]
    if (first !== undefined && last !== undefined && first.label.length < last.label.length)
      return [first.at, first.label, last.at, last.label]
  }
  throw new Error('precondition: no function whose pc labels differ in length')
}

describe("the clif view's call stack", () => {
  it('moves no line at a step that moves its frames to a pc label of another width', async () => {
    const [short, shortLabel, long, longLabel] = twoLabels()
    const view = VIEWS[1]
    const { host, draw } = mount(view, LINES)
    const stackFrames = () => [...host.querySelectorAll<HTMLElement>('.rxm-frame')]
    const pc = () => stackFrames()[0]?.querySelector('.rxm-ret') as HTMLElement
    /** Each frame's top and height, to the pixel. */
    const boxes = () =>
      stackFrames().map((f) => {
        const b = f.getBoundingClientRect()
        return `${Math.round(b.top)}+${Math.round(b.height)}`
      })
    const at = (where: ClifAt): Counts => ({ depth: 2, cells: 0, boxes: 0, rows: { stack: 2, values: 0 }, at: where })
    let wrapped = false
    for (const w of [...Array.from({ length: 86 }, (_, i) => 60 + 4 * i), view.medium + 20, view.wide + 40]) {
      await resize(host, w)
      draw(at(short))
      expect(pc().textContent, 'precondition: the shorter label').toBe(shortLabel)
      const was = boxes()
      if (lineStarts(stackFrames()[0] as HTMLElement).length > 1) wrapped = true
      draw(at(long))
      expect(pc().textContent, 'precondition: the longer label').toBe(longLabel)
      expect(boxes(), `at ${w} px, each frame's top and height`).toEqual(was)
    }
    expect(wrapped, 'precondition: some width at which the frame goes on below').toBe(true)
  })
})

describe("the room of the llvm view's values", () => {
  /** `SHORT` as an llvm frame early in an instruction, and later in it, more temporaries set. */
  const EARLY: Counts = { ...SHORT, temps: 1 }
  const LATE: Counts = { ...SHORT, temps: 3 }
  /** Both groups' words the longest there is. */
  const LONGEST: Counts = { ...LATE, words: () => LONG }

  it('moves no slot for a temporary set over them, grows for a longer word, which is whole, and stays until a new program', async () => {
    let moves = 0
    let beside = 0
    for (let w = 100; w <= LLVM_VIEW.wide + 700; w += 20) {
      const { host, pane, draw } = mount(LLVM_VIEW, w)
      await frames()
      draw(EARLY)
      const slots = () => Object.fromEntries(Object.entries(places(host)).filter(([name]) => name.startsWith('%r')))
      const at = slots()
      expect(Object.keys(at), 'precondition: the slots drawn').toHaveLength(12)
      draw(LATE)
      expect(rows(host).length, 'precondition: temporaries over the slots').toBe(15)
      expect(slots(), `at ${w} px`).toEqual(at)
      draw(LONGEST)
      const grown = slots()
      if (JSON.stringify(grown) !== JSON.stringify(at)) moves += 1
      const words = rows(host).map((r) => r.querySelector('dd') as HTMLElement)
      expect(words.map((dd) => dd.textContent)).toEqual(Array(15).fill(LONG))
      // A PANEL NARROWER THAN THE ROW HAS ONE TRACK AS WIDE AS ITSELF, and cuts the word; any other has it whole.
      if (tracks(host) > 1) {
        beside += 1
        expect(words.every(whole), `at ${w} px, every word whole`).toBe(true)
      }
      draw(EARLY)
      expect(slots(), `at ${w} px, a step back`).toEqual(grown)
      pane.render(null, controlState(true, 'step 0 of 55'))
      draw(EARLY)
      expect(slots(), `at ${w} px, after a frame of none`).toEqual(grown)
      forget(LLVM_VIEW, pane)
      draw(EARLY)
      expect(slots(), `at ${w} px, a new program`).toEqual(at)
      host.remove()
    }
    expect(moves, 'precondition: widths at which the longer words move the slots').toBeGreaterThan(0)
    expect(beside, 'precondition: widths at which slots with the longest words stand side by side').toBeGreaterThan(0)
  })
})

describe.each(VIEWS)('the $kind view’s values', (view) => {
  it('are one list with no name over it, each word starting a gap after its name’s column', async () => {
    const { host, draw } = mount(view, view.wide)
    draw(ONE_NINE)
    await frames()
    expect([...body(host).children].map((el) => el.tagName)).toEqual(['DL'])
    expect(body(host).querySelector('.value-group-label, .value-mark')).toBeNull()
    for (const r of rows(host)) {
      const [name, dd] = [r.querySelector('dt'), r.querySelector('dd')] as [HTMLElement, HTMLElement]
      const gap = (lineStarts(dd)[0] ?? 0) - name.getBoundingClientRect().right
      expect(gap, r.textContent ?? '').toBeCloseTo(chIn(dd, 1), 0)
    }
  })
})

describe("the llvm view's call stack", () => {
  it('moves no line at a step that moves its frames to a pc label of another width, or to a line of none', async () => {
    const { functions, lines } = factLlvm().listing
    // THE LINES OF ONE FUNCTION, so its name is the same at each and only the label after it changes.
    const [short, long] = functions.flatMap((f, i) => {
      const pcs = lines.slice(f.first_line, functions[i + 1]?.first_line).flatMap((l) => l.pc ?? [])
      const [least, most] = [Math.min(...pcs), Math.max(...pcs)]
      return pcColumn(least).length < pcColumn(most).length ? [least, most] : []
    }) as [number, number]
    const longAt = lines.findIndex((l) => l.pc === long)
    const lineOf = (pc: number | null) => lines.findLastIndex((l, i) => l.pc === pc && i <= longAt)
    const { host, pane } = mount(LLVM_VIEW, LINES)
    const at = (pc: number | null) =>
      (pane as LlvmPane).render(
        llvmFrame({ at: lineOf(pc), next: lineOf(pc), depth: 2, frames: [lineOf(pc), lineOf(short)] }),
        controlState(true, 'step 3 of 55'),
      )
    const callee = () => stackFrames()[0]?.querySelector('.rxm-callee')?.textContent
    const stackFrames = () => [...host.querySelectorAll<HTMLElement>('.rxm-frame')]
    const boxes = () =>
      stackFrames().map((f) => {
        const b = f.getBoundingClientRect()
        return `${Math.round(b.top)}+${Math.round(b.height)}`
      })
    let wrapped = false
    for (let w = 60; w <= 400; w += 4) {
      await resize(host, w)
      at(long)
      const name = callee()
      expect(stackFrames()[0]?.querySelector('.rxm-ret')?.textContent, 'precondition: the longest label').toBe(
        pcColumn(long),
      )
      const was = boxes()
      if (lineStarts(stackFrames()[0] as HTMLElement).length > 1) wrapped = true
      for (const pc of [short, null]) {
        at(pc)
        expect(callee(), 'precondition: the same function').toBe(name)
        expect(boxes(), `at ${w} px, pc ${pc}: each frame's top and height`).toEqual(was)
      }
    }
    expect(wrapped, 'precondition: some width at which the frame goes on below').toBe(true)
  })
})

describe("a heap line's room", () => {
  it('reads back as the text it keeps, where that holds a quote, a backslash and a line break', () => {
    const heap = heapPanel({ name: 'heap', label: 'heap', open: true, onToggle: () => {} })
    document.body.append(heap.panel.el)
    const line = (body: string): HeapView => ({
      count: '',
      items: [{ kind: 'line', lead: '#1', body, refs: [], result: false }],
    })
    heap.show(line('say "hi" \\ to\nme'))
    heap.show(line('0'))
    const li = heap.panel.el.querySelector('.rxm-cell-line') as HTMLElement
    // THE BROWSER'S OWN SERIALIZATION OF THE STRING IT READ (CSSOM's): a quote and a backslash escaped, a line break as
    // its code point.
    expect(getComputedStyle(li, '::after').content, 'the kept text').toBe('"#1 say \\"hi\\" \\\\ to\\a me"')
  })
})
