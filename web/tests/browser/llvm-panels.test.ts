import { beforeAll, describe, expect, it, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { CUT_TEXT, watchCutText } from '../../src/cut-text'
import { EXAMPLES } from '../../src/examples'
import { LlvmPane, type LlvmPanels } from '../../src/llvm-pane'
import type { PaneEvents } from '../../src/pane-chrome'
import type { Shares } from '../../src/panel-stack'
import type { LlvmProgram, LlvmSlot, LlvmState } from '../../src/types'
import { LLVM_PROGRAM, llvmFrame } from '../node/llvm-frames'
import { listWord, valueWord } from '../node/rxm-fixtures'
import { boundary, controlState, frames, hearLoops, inertEvents, panelOf, panelToggle, token } from './harness'
import { type LlvmRun, recordLlvm } from './llvm-run'
import { whole } from './machine-views'

/**
 * THE LLVM VIEW'S VALUES, CALL STACK AND HEAP (LLVM stepper design, *What the view shows*), in a view built by hand over
 * every frame of a real run: the temporaries and the slots share one set of columns, a step moves no slot, however many
 * temporaries it has and at the run's end too, and the result is marked where it stands. What the panels share with the
 * rxm and clif views' is held with those views', in the files over `MACHINE_VIEWS`.
 */

let countdown: LlvmRun
let fact: LlvmRun
let fact12: LlvmRun

beforeAll(async () => {
  await page.viewport(1280, 1000)
  const text = (id: string) => EXAMPLES.find((e) => e.id === id)?.text ?? ''
  countdown = await recordLlvm(text('countdown'))
  fact = await recordLlvm(text('fact'))
  fact12 = await recordLlvm(text('fact-12'))
  watchCutText(document)
})

hearLoops(() => {
  document.body.innerHTML = ''
})

const STYLES = ['instrument', 'terminal', 'paper'] as const

/** Run `check` with the page in `style`, and put back the style it had. */
async function inStyle(style: string, check: () => Promise<void>): Promise<void> {
  const root = document.documentElement
  const was = root.dataset.style
  root.dataset.style = style
  try {
    await check()
  } finally {
    if (was === undefined) delete root.dataset.style
    else root.dataset.style = was
  }
}

type Options = { width?: number; height?: number; on?: PaneEvents; panels?: LlvmPanels; sizes?: Shares }

function mount(program: LlvmProgram, o: Options = {}) {
  const host = document.createElement('section')
  host.className = 'pane'
  host.dataset.kind = 'llvm'
  host.style.height = `${o.height ?? 900}px`
  host.style.width = `${o.width ?? 634}px`
  document.body.append(host)
  const pane = new LlvmPane(host, o.on ?? inertEvents(), o.panels ?? {}, o.sizes ?? {})
  pane.setProgram({ program })
  const draw = (s: LlvmState | null, result = false) => {
    pane.setResult(result)
    pane.render(s, controlState(true, 'step 3 of 55'))
  }
  return { host, pane, draw }
}

const values = (host: HTMLElement) => host.querySelector('.rxm-registers') as HTMLElement
const temps = (host: HTMLElement) => host.querySelector('.value-lines') as HTMLElement
const tempRows = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('.value-lines > .rxm-register')]
const slotRows = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('.rxm-register-list > .rxm-register')]
const marked = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('.rxm-register.is-result')]
const nameOf = (r: HTMLElement) => r.querySelector('dt')?.textContent ?? ''
const ddOf = (r: HTMLElement) => r.querySelector('dd') as HTMLElement
const place = (el: HTMLElement) => {
  const b = el.getBoundingClientRect()
  return [b.left, b.top, b.width, b.height].map((x) => Math.round(x * 10) / 10).join(' ')
}
/** The box of `node`'s text alone, whatever room its element has. */
const textBox = (node: Node): DOMRect => {
  const range = document.createRange()
  range.selectNodeContents(node)
  return range.getBoundingClientRect()
}
/** Where `r`'s name starts, past a mark before it, and where its word ends. */
const nameAt = (r: HTMLElement) => Math.round(textBox(r.querySelector('dt')?.lastChild as Text).left * 10) / 10
const endOf = (r: HTMLElement) => Math.round(textBox(ddOf(r)).right * 10) / 10
const sorted = (xs: Iterable<number>) => [...new Set(xs)].sort((a, b) => a - b)
/** The rows of both groups that stand in a column: all but a checked sum's pair, which has a line of its own. */
const columnRows = (host: HTMLElement) =>
  [...tempRows(host), ...slotRows(host)].filter((r) => !r.classList.contains('is-wide'))
/** Where each slot's row is drawn, its name starts and its word ends, by the slot's name, past any mark before it. */
const slotPlaces = (host: HTMLElement) =>
  new Map(
    slotRows(host).map((r) => [
      nameOf(r).replace('· ', ''),
      `${place(r)}, its name ${nameAt(r)}, its word to ${endOf(r)}`,
    ]),
  )
/** The line over the group named `name`. */
const labelLine = (host: HTMLElement, name: string) =>
  [...host.querySelectorAll<HTMLElement>('.value-group-label')].find(
    (l) => l.firstElementChild?.textContent === name,
  ) as HTMLElement
const last = (run: LlvmRun) => run.frames[run.frames.length - 1] as LlvmState

describe('the llvm values', () => {
  it.each([360, 634, 900])(
    'move no slot or its word, and grow no part of the room over them, at any step of a run, the last one too, %d px wide',
    async (width) => {
      const { host, draw } = mount(countdown.program, { width })
      const end = last(countdown)
      const [first] = countdown.frames
      expect(first?.temps.length, 'precondition: a run that begins with no temporary').toBe(0)
      expect(
        Math.max(...countdown.frames.map((f) => f.temps.length)),
        'precondition: more than one at once',
      ).toBeGreaterThan(1)
      draw(first ?? null)
      await frames()
      const room = temps(host).getBoundingClientRect().height
      expect(room, 'the room, with nothing in it').toBeGreaterThan(0)
      let was = new Map<string, string>()
      let depth = 0
      let dimmed: readonly string[] = []
      const written = new Set<string>()
      const tops = new Set<number>()
      for (const f of countdown.frames) {
        draw(f, f === end)
        expect(tempRows(host).length, `step ${f.step}`).toBe(f.temps.length)
        expect(temps(host).getBoundingClientRect().height, `step ${f.step}: the room`).toBeCloseTo(room, 1)
        const now = slotPlaces(host)
        // A CALL OR A RETURN CHANGES WHOSE SLOTS THEY ARE, and each function's first is in the same place.
        if (f.depth === depth)
          for (const [name, at] of now) {
            if (was.has(name)) expect(at, `step ${f.step}: ${name}`).toBe(was.get(name))
            if (dimmed.includes(name) && f.slots.some((s) => s.name === name && s.written)) written.add(name)
          }
        depth = f.depth
        dimmed = f.slots.filter((s) => !s.written).map((s) => s.name)
        const top = slotRows(host)[0]?.getBoundingClientRect().top
        if (top !== undefined) tops.add(Math.round(top * 10) / 10)
        was = now
      }
      expect([...tops], "the first slot's row, at every step").toHaveLength(1)
      const digits = new Set([...written].map((name) => /^%r(\d+)$/.exec(name)?.[1]?.length))
      expect(digits, 'precondition: a first write to a slot of one digit and to one of two').toEqual(
        new Set([undefined, 1, 2]),
      )
    },
  )

  // THE VIEW'S WIDTH BESIDE THE SOURCE in a window 1440, 1280 and 390 px wide.
  it.each([
    [714, 3],
    [634, 2],
    [189, 1],
  ])(
    'start the names and end the words of both groups at the same places, %d px wide, %d to a line',
    async (width, n) => {
      const { host, draw } = mount(countdown.program, { width })
      const names = { temps: [] as number[], slots: [] as number[] }
      const ends = { temps: [] as number[], slots: [] as number[] }
      let marks = 0
      draw(countdown.frames[0] ?? null)
      await frames()
      for (const f of countdown.frames) {
        draw(f)
        for (const r of columnRows(host)) {
          const group = tempRows(host).includes(r) ? 'temps' : 'slots'
          names[group].push(nameAt(r))
          ends[group].push(endOf(r))
          if (r.querySelector('.value-mark') !== null) marks += 1
        }
      }
      expect(marks, 'precondition: slots drawn behind a mark').toBeGreaterThan(0)
      expect(sorted(names.slots), "the slots' names").toHaveLength(n)
      expect(sorted(ends.slots), "the slots' words").toHaveLength(n)
      // THE FIRST TWO COLUMNS AND NOT EVERY ONE, as a run need not set enough temporaries at once to reach a third.
      const some = Math.min(n, 2)
      expect(sorted(names.temps).slice(0, some), "the temporaries' names").toEqual(sorted(names.slots).slice(0, some))
      expect(sorted(ends.temps).slice(0, some), "the temporaries' words").toEqual(sorted(ends.slots).slice(0, some))
      expect(sorted([...names.temps, ...names.slots]), 'no place of the temporaries’ own').toEqual(sorted(names.slots))
      expect(sorted([...ends.temps, ...ends.slots]), 'nor for their words').toEqual(sorted(ends.slots))
    },
  )

  it('keep a word’s last digit where it is as it gains digits, and move it once, when its room grows', async () => {
    const { host, draw } = mount(fact12.program)
    const end = last(fact12)
    draw(fact12.frames[0] ?? null)
    await frames()
    /** The runs of steps between which the words' ends moved: where they were, and how long the words were. */
    const spans: { readonly ends: number[]; readonly lengths: Set<number> }[] = []
    const tops = new Set<number>()
    for (const f of fact12.frames) {
      draw(f, f === end)
      const [first] = slotRows(host)
      if (first === undefined) continue
      tops.add(Math.round(first.getBoundingClientRect().top * 10) / 10)
      // THE FIRST SLOT IS IN THE FIRST COLUMN, whatever the room.
      if (spans.at(-1)?.ends[0] !== endOf(first)) spans.push({ ends: [endOf(first)], lengths: new Set() })
      const span = spans.at(-1) as (typeof spans)[number]
      for (const r of columnRows(host)) {
        span.ends.push(endOf(r))
        span.lengths.add(ddOf(r).textContent?.length ?? 0)
        expect(whole(ddOf(r)), `step ${f.step}: ${r.textContent}`).toBe(true)
      }
    }
    expect(
      spans.map((s) => sorted(s.ends).length),
      'one end in each of two columns, before the room grew and after',
    ).toEqual([2, 2])
    const [before, after] = spans.map((s) => sorted(s.lengths))
    expect(before?.length, 'precondition: words of many lengths before').toBeGreaterThan(4)
    expect(after?.length, 'precondition: and after').toBeGreaterThan(4)
    expect(Math.max(...(after ?? [])), 'precondition: a word too long for the first room').toBeGreaterThan(
      Math.max(...(before ?? [])),
    )
    expect([...tops], "the first slot's row, at every step").toHaveLength(1)
  })

  it('give a checked sum’s pair a line of its own, whole, ending where the last column does', async () => {
    const { host, draw } = mount(countdown.program)
    const slots: LlvmSlot[] = [0, 1].map((i) => ({ name: `%r${i}`, word: valueWord('4'), written: true }))
    const temp = (name: string, word: string) => ({ name, word: valueWord(word) })
    const sum = [temp('%r0.v', '4'), temp('%addo', '{ 120, false }'), temp('%add', '120'), temp('%ovf', 'false')]
    draw(llvmFrame({ slots, slots_len: 2, temps: sum }))
    await frames()
    const ends = sorted(slotRows(host).map(endOf))
    expect(ends, 'two columns').toHaveLength(2)
    const [before, pair, ...after] = tempRows(host) as [HTMLElement, HTMLElement, HTMLElement, HTMLElement]
    expect(whole(ddOf(pair))).toBe(true)
    expect(nameAt(pair)).toBe(nameAt(before))
    expect(endOf(pair), "the last column's end").toBe(ends[1])
    const top = (r: HTMLElement) => Math.round(r.getBoundingClientRect().top)
    const line = pair.getBoundingClientRect().height
    expect([before, pair, ...after].map((r) => Math.round((top(r) - top(before)) / line))).toEqual([0, 1, 2, 2])
  })

  it.each([714, 634, 189])(
    'keep room over the slots for as many temporaries as the program ever has at once, a pair among them, %d px wide',
    async (width) => {
      const program = { ...LLVM_PROGRAM, temps_room: 6 }
      const { host, draw } = mount(program, { width })
      const slots: LlvmSlot[] = [{ name: '%r0', word: valueWord('1'), written: true }]
      const top = () => Math.round((slotRows(host)[0]?.getBoundingClientRect().top ?? 0) * 10) / 10
      draw(llvmFrame({ slots, slots_len: 1 }))
      await frames()
      const none = top()
      for (let pair = 0; pair < 6; pair += 1) {
        const temps = Array.from({ length: 6 }, (_, i) => ({
          name: `%t${i}`,
          word: valueWord(i === pair ? '{ 1, false }' : String(i)),
        }))
        draw(llvmFrame({ temps, slots, slots_len: 1 }))
        expect(tempRows(host), 'precondition: all drawn').toHaveLength(6)
        const foot = Math.max(...tempRows(host).map((r) => r.getBoundingClientRect().bottom))
        expect(foot, `the pair at ${pair}: the last inside the room`).toBeLessThanOrEqual(
          labelLine(host, 'slots').getBoundingClientRect().top + 0.5,
        )
        expect(top(), `the pair at ${pair}: the slots`).toBe(none)
      }
    },
  )

  it('mark the result where it stands and light its cells, and move nothing as they do', async () => {
    const { host, draw } = mount(countdown.program)
    const end = last(countdown)
    expect([end.returned, end.result?.len], 'precondition: main returned a list of four').toEqual(['%rr.v', 4])
    draw(end, false)
    await frames()
    // THE MARKED ROW IS WIDER, for the word after its value: where it starts, its line and its value's end stay.
    const placed = () => [
      ...[...host.querySelectorAll<HTMLElement>('.rxm-register:not(.value-lines > *), .rxm-cell-line, .rxm-frame')].map(
        place,
      ),
      ...[...host.querySelectorAll<HTMLElement>('.rxm-note, .value-group-label, .panel')].map(place),
      ...tempRows(host).map((r) => {
        const b = r.getBoundingClientRect()
        return [b.left, b.top, b.height, nameAt(r), endOf(r)].map((x) => Math.round(x * 10) / 10).join(' ')
      }),
    ]
    const [before, unmarked] = [placed(), marked(host).length]
    expect(unmarked, 'precondition: nothing marked').toBe(0)
    expect(host.querySelectorAll('.rxm-cell-line.is-result'), 'precondition: no cell lit').toHaveLength(0)
    draw(end, true)
    await frames()
    expect(placed()).toEqual(before)
    const [row] = marked(host)
    expect(marked(host)).toHaveLength(1)
    expect(tempRows(host), 'among the temporaries').toContain(row)
    expect(nameOf(row as HTMLElement)).toBe('%rr.v')
    const word = row?.querySelector('.result-word') as HTMLElement
    expect(word.textContent).toBe('result')
    // AN EMPTY INLINE BLOCK STANDS ON ITS LINE'S BASELINE.
    const [foot, valueFoot] = [word, ddOf(row as HTMLElement)].map((el) => {
      const probe = document.createElement('span')
      probe.style.display = 'inline-block'
      el.append(probe)
      const { bottom } = probe.getBoundingClientRect()
      probe.remove()
      return bottom
    })
    expect(foot, 'the word, smaller, on the line the value stands on').toBeCloseTo(valueFoot ?? 0, 0)
    expect(getComputedStyle(row as HTMLElement).backgroundColor, 'its tint').toBe(
      token('--result-bg', 'background-color'),
    )
    expect(getComputedStyle(row as HTMLElement).boxShadow, 'its edge').toContain(token('--result'))
    expect(host.querySelectorAll('.rxm-cell-line.is-result'), 'the cells of the list').toHaveLength(4)
  })

  // fact-12's NINE DIGITS TAKE THE SECOND ROOM, which with the word fills a panel 189 px wide in the style whose font is
  // the app's own. The others draw with the machine's, so for them only widths with room to spare in any font.
  it.each([
    ['instrument', 714],
    ['instrument', 634],
    ['instrument', 189],
    ['terminal', 714],
    ['terminal', 634],
    ['paper', 714],
    ['paper', 634],
  ])(
    'keep the result’s value where it is as the mark comes, whole beside its word, in %s, %d px wide',
    async (style, width) => {
      await inStyle(style, async () => {
        for (const run of [countdown, fact12]) {
          const { host, draw } = mount(run.program, { width })
          const row = () => tempRows(host).at(-1) as HTMLElement
          draw(last(run), false)
          await frames()
          expect(nameOf(row()), 'precondition: the result, last').toBe('%rr.v')
          const end = textBox(ddOf(row())).right
          draw(last(run), true)
          await frames()
          expect(marked(host), 'precondition: marked').toEqual([row()])
          // HALF A PIXEL, as whether an engine rounds a font's widths to whole pixels decides the last fraction of one.
          expect(Math.abs(textBox(ddOf(row())).right - end), 'px the value moved').toBeLessThan(0.5)
          const word = row().querySelector('.result-word') as HTMLElement
          expect([whole(ddOf(row())), whole(word)]).toEqual([true, true])
          expect(textBox(word).left, 'the word, apart from the value').toBeGreaterThan(end + 1)
          host.remove()
        }
      })
    },
  )

  // EVERY WIDTH FROM ONE THAT CUTS THE VALUE TO ONE WITH ROOM FOR BOTH, whose bounds a font moves: what holds at each.
  it.each(STYLES)(
    'keep the result’s word whole, with no tooltip, on a line no taller, however narrow, in %s',
    async (style) => {
      await inStyle(style, async () => {
        const { host, draw } = mount(fact12.program, { width: 140 })
        await frames()
        const end = last(fact12)
        const cuts = new Set<boolean>()
        for (let width = 140; width <= 260; width += 1) {
          host.style.width = `${width}px`
          draw(end, false)
          const height = tempRows(host).at(-1)?.getBoundingClientRect().height ?? 0
          draw(end, true)
          const row = marked(host)[0] as HTMLElement
          const word = row.querySelector('.result-word') as HTMLElement
          word.dispatchEvent(new PointerEvent('pointerover', { bubbles: true }))
          expect(word.title, `at ${width} px`).toBe('')
          const box = word.getBoundingClientRect()
          expect(textBox(word).right, `at ${width} px: inside its box`).toBeLessThanOrEqual(box.right)
          expect(box.right, `at ${width} px: inside the mark`).toBeLessThan(row.getBoundingClientRect().right)
          expect(row.getBoundingClientRect().height - height, `at ${width} px: one line`).toBeLessThan(1)
          const body = values(host)
          expect(body.scrollWidth, `at ${width} px: the panel scrolls sideways`).toBeLessThanOrEqual(body.clientWidth)
          cuts.add(whole(ddOf(row)))
        }
        if (style === 'instrument')
          expect(cuts, 'precondition: a value cut, and one whole').toEqual(new Set([false, true]))
      })
    },
  )

  it('keep a result too long for its line on the line, its word whole beside it and its value whole in the tooltip', async () => {
    const { host, draw } = mount(LLVM_PROGRAM, { width: 170 })
    const LONG = '18446744073709551615'
    const end = llvmFrame({ next: null, temps: [{ name: '%rr.v', word: valueWord(LONG) }], returned: '%rr.v' })
    draw(end)
    await frames()
    const height = tempRows(host)[0]?.getBoundingClientRect().height ?? 0
    draw(end, true)
    await frames()
    const row = marked(host)[0] as HTMLElement
    expect(row.getBoundingClientRect().height - height, 'one line').toBeLessThan(1)
    const word = row.querySelector('.result-word') as HTMLElement
    expect(whole(word), 'the word, whole').toBe(true)
    const [edge, at] = [row.getBoundingClientRect(), word.getBoundingClientRect()]
    expect(at.right, 'the word, inside the row').toBeLessThanOrEqual(edge.right)
    const dd = ddOf(row)
    expect(at.left, 'the word, after the value').toBeGreaterThanOrEqual(dd.getBoundingClientRect().right)
    expect(dd.matches(CUT_TEXT), 'precondition: a text the tooltips watch').toBe(true)
    expect(whole(dd), 'precondition: cut').toBe(false)
    await userEvent.hover(dd, { position: { x: 4, y: height / 2 } })
    expect(dd.title).toBe(LONG)
  })

  it.each([714, 634, 189])('show an ordinary result and its word whole, in the mark, %d px wide', async (width) => {
    const { host, draw } = mount(fact12.program, { width })
    draw(last(fact12), true)
    await frames()
    const row = marked(host)[0] as HTMLElement
    const word = row.querySelector('.result-word') as HTMLElement
    expect(ddOf(row).textContent, 'precondition: nine digits').toBe('479001600')
    expect([whole(ddOf(row)), whole(word)]).toEqual([true, true])
    const [mark, at] = [row.getBoundingClientRect(), textBox(word)]
    expect(at.left, 'the word, after the value').toBeGreaterThan(endOf(row))
    expect(at.right, 'the word, inside the mark').toBeLessThan(mark.right)
    const body = values(host)
    expect(body.scrollWidth, 'the panel scrolls sideways').toBeLessThanOrEqual(body.clientWidth)
  })

  it('are two lists, each under its name, which a screen reader has once', () => {
    const { host, draw } = mount(countdown.program)
    draw(last(countdown))
    const lists = [...values(host).querySelectorAll('dl')]
    expect(lists.map((l) => l.getAttribute('aria-label'))).toEqual(['temporaries', 'slots'])
    for (const list of lists) {
      const name = list.getAttribute('aria-label') ?? ''
      const line = labelLine(host, name)
      expect(line.firstElementChild?.getAttribute('aria-hidden'), `${name}, on the page`).toBe('true')
      expect(line.getBoundingClientRect().bottom).toBeLessThanOrEqual(list.getBoundingClientRect().top + 0.5)
    }
    const [over, under] = [temps(host), labelLine(host, 'slots')].map((el) => el.getBoundingClientRect())
    expect(under?.top, "the slots' name, under the temporaries").toBeGreaterThanOrEqual(over?.bottom ?? Infinity)
  })

  it('have the legend beside the name of the slots, whose line stays where it is as the legend comes and goes', async () => {
    const { host, draw } = mount(LLVM_PROGRAM)
    const slot = (written: boolean): LlvmSlot => ({ name: '%r0', word: valueWord('0'), written })
    draw(llvmFrame({ slots: [slot(false)], slots_len: 1 }))
    await frames()
    const line = labelLine(host, 'slots')
    const legend = line.querySelector('.rxm-legend') as HTMLElement
    expect(legend.textContent).toBe('· not written yet')
    const [name, at] = [line.firstElementChild as HTMLElement, legend].map((el) => el.getBoundingClientRect())
    expect(at?.left).toBeGreaterThan(name?.right ?? Infinity)
    expect(at?.top).toBeCloseTo(name?.top ?? 0, 0)
    expect([line.scrollWidth, legend.scrollWidth], 'whole').toEqual([line.clientWidth, legend.clientWidth])
    const was = [place(line), place(slotRows(host)[0] as HTMLElement)]
    draw(llvmFrame({ slots: [slot(true)], slots_len: 1 }))
    await frames()
    expect(host.querySelector('.rxm-legend'), 'precondition: no legend').toBeNull()
    expect([place(labelLine(host, 'slots')), place(slotRows(host)[0] as HTMLElement)]).toEqual(was)
  })

  it.each(STYLES)(
    'give a legend its whole text as a tooltip where its line cuts it, on a line no taller, and move no slot for it, in %s',
    async (style) => {
      await inStyle(style, async () => {
        const { host, draw } = mount(LLVM_PROGRAM, { width: 120 })
        const slot = (written: boolean): LlvmSlot => ({ name: '%r0', word: valueWord('0'), written })
        const placed = () => [place(labelLine(host, 'slots')), place(slotRows(host)[0] as HTMLElement)]
        draw(llvmFrame({ slots: [slot(true)], slots_len: 1 }))
        await frames()
        const without = placed()
        draw(llvmFrame({ slots: [slot(false)], slots_len: 1 }))
        await frames()
        expect(placed()).toEqual(without)
        const legend = host.querySelector('.rxm-legend') as HTMLElement
        // THE APP'S OWN FONT ALONE SAYS WHAT A WIDTH CUTS.
        if (style === 'instrument') expect(whole(legend), 'precondition: cut').toBe(false)
        expect(getComputedStyle(legend).textOverflow, 'the cut, marked').toBe('ellipsis')
        const [line, at] = [labelLine(host, 'slots'), legend].map((el) => el.getBoundingClientRect())
        expect(at?.right, 'inside the line').toBeLessThanOrEqual((line?.right ?? 0) + 0.5)
        await userEvent.hover(legend, { position: { x: 4, y: 4 } })
        if (!whole(legend)) expect(legend.title).toBe('· not written yet')
      })
    },
  )

  it('dim a slot nothing has written behind its mark, and outline what changed, with how many slots are left out under them', async () => {
    const { host, draw } = mount(LLVM_PROGRAM)
    const slots: LlvmSlot[] = [
      { name: '%a0', word: valueWord('4'), written: true },
      { name: '%r0', word: valueWord('0'), written: false },
      { name: '%r1', word: null, written: false },
    ]
    draw(
      llvmFrame({ in_setup: true, slots, slots_len: 70, wrote: '%a0', temps: [{ name: '%1', word: valueWord('4') }] }),
    )
    await frames()
    const [a0, r0, r1] = slotRows(host) as [HTMLElement, HTMLElement, HTMLElement]
    expect([a0, r0, r1].map((r) => [nameOf(r), ddOf(r).textContent])).toEqual([
      ['%a0', '4'],
      ['· %r0', '0'],
      ['· %r1', '—'],
    ])
    expect(Number(getComputedStyle(r1).opacity), 'dimmed').toBeLessThan(1)
    expect(getComputedStyle(a0).opacity, "the caller's value").toBe('1')
    expect(getComputedStyle(a0).outlineStyle, 'what the step wrote').toBe('solid')
    expect(getComputedStyle(r0).outlineStyle).toBe('none')
    expect([a0, r0, r1].map(nameAt), 'each name in its column, past its mark').toEqual([
      nameAt(a0),
      nameAt(r0),
      nameAt(a0),
    ])
    const mark = r1.querySelector('.value-mark') as HTMLElement
    expect(textBox(mark).left, 'the mark, inside the row').toBeGreaterThanOrEqual(r1.getBoundingClientRect().left)
    expect(textBox(mark).right, 'before the name').toBeLessThanOrEqual(nameAt(r1) + 0.5)
    const more = [...values(host).querySelectorAll<HTMLElement>('.rxm-note:not(.rxm-legend)')]
    expect(more.map((p) => p.textContent)).toEqual(['+67 more slots'])
    expect(more[0]?.getBoundingClientRect().top).toBeGreaterThanOrEqual(r1.getBoundingClientRect().bottom - 0.5)
    draw(llvmFrame({ in_setup: true, slots, slots_len: 3, wrote: '%r0' }))
    const zeroed = slotRows(host)[1] as HTMLElement
    expect(getComputedStyle(zeroed).outlineStyle, 'the slot the setup set to 0').toBe('solid')
    expect(ddOf(zeroed).getAttribute('aria-description')).toBe('set to 0 by the setup, not written yet')
    draw(llvmFrame({ slots, slots_len: 3, wrote: '%1', temps: [{ name: '%1', word: valueWord('4') }] }))
    expect(getComputedStyle(tempRows(host)[0] as HTMLElement).outlineStyle, 'a temporary it set').toBe('solid')
  })
})

describe('the llvm heap', () => {
  it('names a cell by the slots and then the temporaries that hold it', async () => {
    const { host, draw } = mount(LLVM_PROGRAM)
    draw(
      llvmFrame({
        temps: [{ name: '%r0.v', word: listWord('1') }],
        slots: [{ name: '%r0', word: listWord('1'), written: true }],
        slots_len: 1,
        heap_len: 1,
        cells: [{ cell: 1, head: valueWord('7'), tail: listWord('0') }],
      }),
    )
    await frames()
    expect(host.querySelector('.rxm-cell-line')?.textContent).toBe('#1 7 → nil ← %r0, %r0.v')
  })
})

describe('the llvm view’s panels', () => {
  const NAMES = ['listing', 'values', 'stack', 'heap']

  it('are the listing, values, call stack and heap, open unless stored closed', () => {
    const open = (host: HTMLElement) => NAMES.map((n) => panelToggle(host, n).getAttribute('aria-expanded') === 'true')
    const { host } = mount(LLVM_PROGRAM)
    expect(NAMES.map((n) => panelOf(host, n).querySelector('.panel-name')?.textContent)).toEqual([
      'listing',
      'values',
      'call stack',
      'heap',
    ])
    expect(open(host)).toEqual([true, true, true, true])
    // A VIEW STORED WHEN IT HAD ITS LISTING ALONE says nothing of the others.
    expect(open(mount(LLVM_PROGRAM, { panels: { listing: false } }).host)).toEqual([false, true, true, true])
    expect(open(mount(LLVM_PROGRAM, { panels: { values: false, stack: false, heap: false } }).host)).toEqual([
      true,
      false,
      false,
      false,
    ])
  })

  it('give the values and the call stack as much of the height as the listing, and the heap half of it, until a share is stored', async () => {
    const { host } = mount(fact.program, { height: 1600 })
    await frames()
    const height = (el: Element | null) => el?.getBoundingClientRect().height ?? 0
    const listing = height(panelOf(host, 'listing'))
    expect(listing, 'precondition: the listing drawn').toBeGreaterThan(0)
    expect(height(host.querySelector('.rxm-machine')) / listing, 'the row').toBeCloseTo(1, 2)
    expect(height(host.querySelector('.machine-heap')) / listing, 'the heap').toBeCloseTo(0.5, 2)
  })

  it('report a toggle by the panel’s name, and are drawn at the stored shares', async () => {
    const panel = vi.fn()
    const { host } = mount(fact.program, { on: inertEvents({ panel }) })
    for (const n of NAMES) await userEvent.click(panelToggle(host, n))
    expect(panel.mock.calls).toEqual(NAMES.map((n) => [n, false]))
    const shares = mount(fact.program, { sizes: { machine: 3 }, height: 1600 }).host
    await frames()
    expect(boundary(shares, 'listing', 'machine'), 'a boundary to drag').not.toBeNull()
    const height = (el: Element | null) => el?.getBoundingClientRect().height ?? 0
    expect(height(shares.querySelector('.rxm-machine'))).toBeGreaterThan(height(panelOf(shares, 'listing')))
  })

  it('empty with no module and with a refusal, and draw again at the next frame', async () => {
    const { host, pane, draw } = mount(countdown.program)
    draw(last(countdown), true)
    expect(slotRows(host).length, 'precondition: slots drawn').toBeGreaterThan(0)
    for (const none of [null, { error: 'no reason', trapped: null }]) {
      pane.setProgram(none)
      draw(null)
      expect(host.querySelectorAll('.rxm-register, .rxm-frame, .rxm-cell-line')).toHaveLength(0)
      pane.setProgram({ program: countdown.program })
      draw(last(countdown), true)
      expect(marked(host)).toHaveLength(1)
    }
    await frames()
  })

  it('name the functions the run is in, top first, each at its pc', () => {
    const { host, draw } = mount(fact.program)
    const deep = fact.frames.reduce((a, f) => (f.depth > a.depth ? f : a))
    expect(deep.depth, 'precondition: several frames deep').toBeGreaterThan(3)
    draw(deep)
    const rows = [...host.querySelectorAll('.rxm-frame')].map((r) => r.textContent?.trim() ?? '')
    expect(rows).toHaveLength(deep.depth)
    expect(rows[rows.length - 1], 'the first call').toMatch(/^\$main pc\d+$/)
    for (const r of rows.slice(0, -1)) expect(r).toMatch(/^fact\.\d+/)
  })
})
