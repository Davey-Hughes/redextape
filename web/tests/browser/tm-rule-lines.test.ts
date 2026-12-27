import { beforeAll, describe, expect, it, vi } from 'vitest'
import { cdp, page, userEvent } from 'vitest/browser'
import init, { compile } from '../../../pkg/redextape_wasm.js'
import { watchCutText } from '../../src/cut-text'
import type { LanguageId } from '../../src/lsp-protocol'
import { TM_RADIUS } from '../../src/protocol'
import { centredScrollTop, ROW_HEIGHT, type RuleForm, StateIndex } from '../../src/state-table'
import { TmPane } from '../../src/tm-pane'
import type { TmProgram, TmState } from '../../src/types'
import { DEFAULT_TM_DISPLAY } from '../../src/workspace'
import { COMPILED, state as cellState, tapeNamesOf, tmFrame } from '../node/tm-machines'
import { chromiumOnly } from './engine'
import { example } from './examples-fixture'
import { controlState, frames, hearLoops, inertEvents, menuOf, moreOf, pick } from './harness'
import { whole } from './machine-views'

/**
 * A SYMBOLIC MACHINE'S LIST AS IT IS DRAWN, in both its forms (the symbolic TM design, *Web*): its columns and what
 * they cut, what a narrow view does, the marks, what a screen reader is given, and the switch between the forms.
 * `state-table.test.ts` holds which line is which. The machines are the examples', compiled in the page, in a TM view
 * built by hand at a width each case names.
 */

type Run = { readonly program: TmProgram; readonly states: readonly TmState[] }

let sum: Run
let map: Run

/** `id`'s symbolic machine and the first `steps` frames of its run, those in the state named `only` where one is. */
function run(id: string, language: LanguageId, steps: number, only?: string): Run {
  const { session } = compile(example(id, language).text, 'symbolic', null, language) as {
    session: { tmProgram(): TmProgram; tmState(radius: number): TmState; stepTm(): boolean; free(): void }
  }
  const program = session.tmProgram()
  const states: TmState[] = []
  do {
    const state = session.tmState(TM_RADIUS)
    if (only === undefined || program.states[state.state]?.name === only) states.push(state)
  } while (states.length < steps && session.stepTm())
  session.free()
  return { program, states }
}

/** `program` with one state for each set of lengths its rules' parts have, which is all a line's layout goes by. */
function shapes(program: TmProgram): TmProgram {
  const seen = new Set<string>()
  const name = (id: number) => program.states[id]?.name ?? ''
  const kept = program.states.filter((s) => {
    const shape = s.rules.map((r) => ['parts' in r ? r.parts.map((p) => p.length) : '', name(r.next).length])
    const key = JSON.stringify([s.name.length, shape])
    return !seen.has(key) && seen.add(key)
  })
  // THE STATES GONE TO COME AFTER, WITH NO RULES: a goto reads its state's name in the program.
  const next = [...new Set(kept.flatMap((s) => s.rules.map((r) => r.next)))]
  const states = kept.map((s) => ({
    ...s,
    rules: s.rules.map((r) => ({ ...r, next: kept.length + next.indexOf(r.next) })),
  }))
  return {
    ...program,
    states: [...states, ...next.map((id) => ({ name: name(id), accept: false, rules: [], instr: null }))],
  }
}

beforeAll(async () => {
  await page.viewport(1600, 1000)
  await init()
  sum = run('sum-to', 'redextape', 1000)
  map = run('map-fold', 'redextape_ml', 1)
  watchCutText(document)
})

hearLoops(() => {
  document.body.innerHTML = ''
})

/** `program`'s view, `width` by `height`, its rules in `form`, or in none stored; `shown` draws a frame of a run. */
function view(program: TmProgram, width: number, form?: RuleForm, height = 900) {
  const host = document.createElement('section')
  host.className = 'pane'
  host.dataset.kind = 'tm'
  host.style.cssText = `width: ${width}px; height: ${height}px`
  document.body.append(host)
  const tmDisplay = vi.fn()
  const display = { ...DEFAULT_TM_DISPLAY, ...(form === undefined ? {} : { rules: form }) }
  const pane = new TmPane(host, inertEvents({ tmDisplay }), {}, display)
  pane.setProgram(program, tapeNamesOf(program))
  const list = host.querySelector('.state-table') as HTMLElement
  const show = async (state: TmState | undefined) => {
    pane.render(state ?? null, controlState(true, `step ${state?.step}`))
    await frames()
  }
  return { host, pane, list, show, tmDisplay }
}

const rowsIn = (list: HTMLElement) => [...list.querySelectorAll<HTMLElement>('.state-row')]
const cellOf = (row: HTMLElement) => row.querySelector('.state-cell') as HTMLElement
const partsOf = (row: HTMLElement) => [...row.querySelectorAll<HTMLElement>('.rule-part')]
/** What a row reads, its columns a space apart. */
const reads = (row: HTMLElement) =>
  partsOf(row)
    .map((el) => el.textContent)
    .filter((text) => text !== '')
    .join(' ')
/** The parts of `row` that are drawn: not empty, and not left out below the line for want of room. */
const drawnIn = (row: HTMLElement) =>
  partsOf(row).filter(
    (el) => el.textContent !== '' && el.getBoundingClientRect().top < row.getBoundingClientRect().bottom,
  )
/** The parts of `row` that are not drawn whole, one left out among them. One set inline has no box to cut it. */
const cutIn = (row: HTMLElement) =>
  partsOf(row).filter(
    (el) =>
      el.textContent !== '' && getComputedStyle(el).display !== 'inline' && !(drawnIn(row).includes(el) && whole(el)),
  )
/** The width of `text` in `list`'s own font. */
const widthOf = (list: HTMLElement, text: string) => {
  const ruler = document.createElement('span')
  ruler.style.cssText = 'position: absolute'
  ruler.textContent = text
  cellOf(rowsIn(list)[0] as HTMLElement).append(ruler)
  const { width } = ruler.getBoundingClientRect()
  ruler.remove()
  return width
}
/** The width of a character of `list`'s text, the unit its columns are given in. */
const chOf = (list: HTMLElement) => widthOf(list, '0'.repeat(100)) / 100
/** The room `el`'s text has in it. */
const roomOf = (el: HTMLElement) =>
  el.getBoundingClientRect().width - Number.parseFloat(getComputedStyle(el).paddingInlineStart)
const indexOf = (row: HTMLElement) => Number(row.getAttribute('aria-rowindex')) - 1
/** Whether the whole of `row` is inside `list`'s box, but for the pixel a fraction in the box's height can take. */
const inSight = (list: HTMLElement, row: HTMLElement | undefined) => {
  if (row === undefined) return false
  const [box, own] = [list.getBoundingClientRect(), row.getBoundingClientRect()]
  return own.top >= box.top - 1 && own.bottom <= box.bottom + 1
}
const follows = (host: HTMLElement) => host.querySelector('.table-reattach')?.getAttribute('aria-pressed')

/** Every row of `list`, each given to `check` once, a window of them at a time. */
async function everyRow(list: HTMLElement, check: (row: HTMLElement) => void): Promise<number> {
  const count = Number(list.getAttribute('aria-rowcount'))
  let next = 0
  while (next < count) {
    list.scrollTop = next * ROW_HEIGHT
    list.dispatchEvent(new Event('scroll'))
    const from = next
    for (const row of rowsIn(list)) {
      if (indexOf(row) !== next) continue
      check(row)
      next += 1
    }
    if (next === from) throw new Error(`row ${next} was not drawn`)
  }
  return next
}

const STYLES = ['instrument', 'paper', 'terminal'] as const

/** Runs `check` in each style, whose fonts are not one, and puts the page's own back. */
async function inEachStyle(check: (style: string) => Promise<void>): Promise<void> {
  const root = document.documentElement
  const { style } = root.dataset
  try {
    for (const each of STYLES) {
      root.dataset.style = each
      await frames()
      await check(each)
    }
  } finally {
    if (style === undefined) delete root.dataset.style
    else root.dataset.style = style
  }
}

/** Where each column's text starts on `row`, from the list's left edge, by the column's class. */
function lefts(list: HTMLElement, row: HTMLElement): [string, number][] {
  const from = list.getBoundingClientRect().left
  return partsOf(row).map((el) => {
    const pad = Number.parseFloat(getComputedStyle(el).paddingInlineStart)
    return [
      el.className.replace('rule-part ', ''),
      Math.round((el.getBoundingClientRect().left + pad - from) * 100) / 100,
    ]
  })
}

describe('the columns of a symbolic machine’s rules', () => {
  /** `within`: how far past the start of what a rule does its `goto` may stand, in characters. */
  it.each([
    { form: 'compact', width: 744, within: 68 },
    { form: 'compact', width: 1500, within: 68 },
    { form: 'split', width: 744, within: 33 },
    { form: 'split', width: 1500, within: 33 },
    { form: 'split', width: 390, within: 33 },
    { form: 'split', width: 300, within: 33 },
  ] as const)(
    'stand at one place on every row, the goto near its rule, $form at $width px, in every style',
    async ({ form, width, within }) => {
      for (const { program } of [sum, map]) {
        const { host, list } = view(program, width, form)
        await inEachStyle(async (style) => {
          const at = new Map<string, Set<number>>()
          await everyRow(list, (row) => {
            if (!cellOf(row).classList.contains(`is-${form}`)) return
            for (const [column, left] of lefts(list, row)) at.set(column, (at.get(column) ?? new Set()).add(left))
          })
          for (const [column, seen] of at) expect([...seen], `${style}: ${column}`).toHaveLength(1)
          const left = (column: string) => [...(at.get(column) ?? [])][0] ?? Number.NaN
          expect(left('rule-name'), style).toBeLessThan(left('rule-when'))
          expect(left('rule-when'), `${style}: a rule with no condition starts in the condition’s column`).toBe(
            left('rule-does'),
          )
          expect(left('rule-does is-under'), style).toBeGreaterThan(left('rule-does'))
          expect(left('rule-goto'), style).toBeGreaterThan(left('rule-does is-under'))
          expect((left('rule-goto') - left('rule-does')) / chOf(list), style).toBeLessThan(within)
        })
        host.remove()
      }
    },
    60_000,
  )

  it.each(['compact', 'split'] as const)(
    'cut no name, condition or goto in a view of 744 px, %s',
    async (form) => {
      for (const { program } of [sum, map]) {
        const { host, list } = view(program, 744, form)
        await inEachStyle(async (style) => {
          const cut: string[] = []
          const rows = await everyRow(list, (row) => {
            const may = (el: HTMLElement) => form === 'compact' && el.classList.contains('rule-does')
            if (!cutIn(row).every(may)) cut.push(reads(row))
          })
          expect(rows, 'precondition: the whole list was read').toBeGreaterThan(50)
          expect(cut, style).toEqual([])
        })
        host.remove()
      }
    },
    60_000,
  )

  it.each([
    { form: 'compact', width: 744 },
    { form: 'compact', width: 390 },
    { form: 'split', width: 390 },
    { form: 'split', width: 154 },
  ] as const)(
    'read whole in the tooltip of a line with a part cut, and of no other, $form at $width px',
    async ({ form, width }) => {
      const { list } = view(map.program, width, form)
      await frames()
      const shown = (cut: boolean) =>
        rowsIn(list).find((row) => inSight(list, row) && partsOf(row).length > 2 && cutIn(row).length > 0 === cut)
      const found = async (cut: boolean) => {
        for (let top = 0; shown(cut) === undefined && top < list.scrollHeight; top += 400) {
          list.scrollTop = top
          await frames()
        }
        return shown(cut)
      }
      const line = await found(true)
      if (line === undefined) throw new Error('precondition: some line has a part cut')
      const seen = drawnIn(line)
      expect(seen.length, 'precondition: parts to point at').toBeGreaterThan(1)
      for (const el of seen) {
        await userEvent.hover(el, { position: { x: 4, y: 12 } })
        expect(cellOf(line).title).toBe(reads(line))
        expect(el.title, 'said once, by the line').toBe('')
      }
      if (width === 154) return
      list.scrollTop = 0
      await frames()
      const uncut = await found(false)
      if (uncut === undefined) throw new Error('precondition: some line is whole')
      await userEvent.hover(partsOf(uncut)[0] as HTMLElement, { position: { x: 4, y: 12 } })
      expect(uncut.outerHTML).not.toContain('title=')
    },
  )
})

describe('a narrow view', () => {
  // AT 154 PX THE PART LEFT OUT HAS ROOM FOR ITS TEXT BELOW THE LINE, so nothing on the line or off it is cut.
  it.each([390, 154])('reads a line whole in its tooltip where only a part is left out, at %s px', async (width) => {
    const { list } = view(sum.program, width)
    await frames()
    const found = () =>
      rowsIn(list).find((row) => {
        const out = partsOf(row).filter((el) => el.textContent !== '' && !drawnIn(row).includes(el))
        const below = width === 390 || out.every(whole)
        return inSight(list, row) && out.length > 0 && below && drawnIn(row).every(whole)
      })
    for (let top = 0; found() === undefined && top < list.scrollHeight; top += 400) {
      list.scrollTop = top
      await frames()
    }
    const line = found()
    if (line === undefined) throw new Error('precondition: some line has only a part left out')
    await userEvent.hover(partsOf(line)[0] as HTMLElement, { position: { x: 4, y: 12 } })
    expect(cellOf(line).title).toBe(reads(line))
  })

  it.each([
    { form: 'compact', width: 600 },
    { form: 'compact', width: 390 },
    { form: 'split', width: 390 },
  ] as const)(
    'cuts no goto, $form at $width px, in every style',
    async ({ form, width }) => {
      for (const { program } of [sum, map]) {
        const { host, list } = view(program, width, form)
        await inEachStyle(async (style) => {
          const cut: string[] = []
          let gotos = 0
          await everyRow(list, (row) => {
            const to = row.querySelector<HTMLElement>('.rule-goto')
            if (to === null) return
            gotos += 1
            const past = to.getBoundingClientRect().right > list.getBoundingClientRect().left + list.clientWidth
            if (past || !whole(to)) cut.push(reads(row))
          })
          expect(gotos, 'precondition: rules with a goto').toBeGreaterThan(40)
          expect(cut, `${style}: ${cut.length} of ${gotos}`).toEqual([])
        })
        host.remove()
      }
    },
    60_000,
  )

  it.each([600, 390])(
    'keeps a compact rule on one line, where what it does gives way first and then its condition, at %s px',
    async (width) => {
      const { list } = view(map.program, width)
      const ch = chOf(list)
      const gave = new Set<string>()
      await everyRow(list, (row) => {
        const line = row.getBoundingClientRect()
        const parts = drawnIn(row)
        for (const el of parts) {
          const own = el.getBoundingClientRect()
          expect(own.top >= line.top && own.bottom <= line.bottom, `one line: ${reads(row)}`).toBe(true)
        }
        for (const [i, el] of parts.entries()) {
          const before = parts[i - 1]
          if (before === undefined) continue
          const gap = el.getBoundingClientRect().left - before.getBoundingClientRect().right
          expect(gap / ch, `the next part follows on: ${reads(row)}`).toBeCloseTo(1.5, 1)
        }
        const cut = cutIn(row)
        for (const el of cut) gave.add(el.className)
        expect(
          cut.filter((el) => el.matches('.rule-name, .rule-goto')),
          reads(row),
        ).toEqual([])
        const does = row.querySelector('.rule-does')
        if (does !== null && cut.some((el) => el.matches('.rule-when'))) {
          expect(parts, `gave way first: ${reads(row)}`).not.toContain(does)
        }
      })
      expect(gave, 'precondition: what a rule does is cut').toContain('rule-part rule-does is-under')
    },
    60_000,
  )

  /**
   * **THE ROOM OF THE BOX, IN CHARACTERS**: an ellipsis is not in the page's text, and an engine with no room for one
   * draws the bare fragment, which reads as another register.
   */
  it.each(['compact', 'split'] as const)(
    'draws no part of a rule with room for less than three characters and an ellipsis, at any width, %s',
    async (form) => {
      const programs = [shapes(sum.program), shapes(map.program)]
      for (const program of programs) {
        const { host, list } = view(program, 744, form, 24_000)
        await inEachStyle(async (style) => {
          const [ch, ellipsis] = [chOf(list), widthOf(list, '…')]
          const rows = rowsIn(list)
          expect(rows, 'precondition: every row is drawn').toHaveLength(Number(list.getAttribute('aria-rowcount')))
          const bad = new Set<string>()
          const seen = { cut: 0, left: 0 }
          for (let width = 154; width <= 760; width += 3) {
            host.style.width = `${width}px`
            for (const row of rows) {
              const drawn = drawnIn(row)
              const cut = drawn.filter((el) => getComputedStyle(el).display !== 'inline' && !whole(el))
              const says = (what: string) => bad.add(`${width} px: ${what}: ${reads(row)}`)
              for (const el of cut) {
                // A split line's columns narrow without that floor, and the machine's font can be a wide one.
                const three = form === 'compact' || style === 'instrument'
                const least = three && el.matches('.rule-when, .rule-does') ? 3 : 2
                if (roomOf(el) < least * ch + ellipsis) says(`${el.className} has ${(roomOf(el) / ch).toFixed(1)}`)
              }
              seen.cut += cut.length
              const out = partsOf(row).filter((el) => el.textContent !== '' && !drawn.includes(el))
              if (out.length === 0) continue
              seen.left += 1
              if (form === 'split' || out.some((el) => !el.matches('.rule-when, .rule-does'))) says('left out')
              // WHAT IS LEFT OUT TAKES NO ROOM: the goto follows on, and there was none for it there.
              const right = (el: HTMLElement | undefined) => el?.getBoundingClientRect().right ?? Number.NaN
              const to = drawn.at(-1)
              // A STATE'S SECOND RULE HAS NO NAME TO DRAW, and keeps the name's place.
              const gap = (to?.getBoundingClientRect().left ?? Number.NaN) - right(drawn.at(-2) ?? partsOf(row)[0])
              if (!(Math.abs(gap / ch - 1.5) < 0.1)) says(`a gap of ${(gap / ch).toFixed(1)}`)
              if (right(cellOf(row)) - right(to) > 6.1 * ch) says('left out with room for it')
            }
          }
          expect([...bad].slice(0, 12), `${style}: ${bad.size}`).toEqual([])
          expect(seen.cut, 'precondition: parts were cut').toBeGreaterThan(100)
          if (form === 'compact') expect(seen.left, 'precondition: parts were left out').toBeGreaterThan(100)
        })
        host.remove()
      }
    },
    120_000,
  )

  it.each(['compact', 'split'] as const)(
    'leaves something of the name and of the goto where there is not room for both, %s',
    async (form) => {
      const { list } = view(sum.program, 154, form)
      const ch = chOf(list)
      let tight = 0
      await everyRow(list, (row) => {
        const [name, to] = ['.rule-name', '.rule-goto'].map((s) => row.querySelector<HTMLElement>(s))
        if (name == null || to == null || name.textContent === '') return
        const right = list.getBoundingClientRect().left + list.clientWidth
        expect(to.getBoundingClientRect().right, reads(row)).toBeLessThanOrEqual(right)
        for (const el of [name, to]) {
          if (whole(el)) continue
          tight += 1
          expect(el.getBoundingClientRect().width / ch, reads(row)).toBeGreaterThan(3)
        }
      })
      expect(tight, 'precondition: some are cut').toBeGreaterThan(10)
    },
  )
})

describe('the marks on a symbolic machine’s rules', () => {
  /** A step about to fire a rule with a condition and three parts, the first of its state. */
  const popping = () => sum.states.find((s) => sum.program.states[s.state]?.name === 'ret.pop.r4')
  const has = (list: HTMLElement, mark: string) => rowsIn(list).filter((row) => row.classList.contains(mark))

  it.each([
    { form: 'compact', lines: 1 },
    { form: 'split', lines: 4 },
  ] as const)(
    'put the state’s on its first line and the rule’s on every line of it, $form',
    async ({ form, lines }) => {
      const { pane, list, show } = view(sum.program, 744, form)
      const state = popping()
      pane.setFocus([state?.state ?? -1])
      await show(state)
      expect(has(list, 'is-current').map((row) => row.querySelector('.rule-name')?.textContent)).toEqual(['ret.pop.r4'])
      expect(has(list, 'is-current')[0]?.getAttribute('aria-current')).toBe('step')
      expect(has(list, 'is-next')).toHaveLength(lines)
      expect(has(list, 'is-next')[0], 'its first is the state’s first').toBe(has(list, 'is-current')[0])
      expect(reads(has(list, 'is-next').at(-1) as HTMLElement)).toContain('goto ret.pop.r3')
      expect(has(list, 'is-focus')).toEqual(has(list, 'is-current'))
      pane.setLink([state?.state ?? -1], false)
      expect(has(list, 'is-linked')).toEqual(has(list, 'is-next'))
      // THE WORDS ONCE, on the line that says the rule.
      expect(rowsIn(list).filter((row) => /fires next/.test(cellOf(row).ariaLabel ?? ''))).toEqual(
        has(list, 'is-current'),
      )
    },
  )

  it.each(['compact', 'split'] as const)(
    'are said with the rule’s whole text, after the state’s name once, %s',
    async (form) => {
      const { list, show } = view(sum.program, 744, form)
      await show(popping())
      const text = 'if stack is number -> r4 := stack, stack := _, move stack L, goto ret.pop.r3'
      const said = page
        .elementLocator(list)
        .getByRole('gridcell', { name: `ret.pop.r4 fires next ${text}`, exact: true })
      expect(said.elements()).toHaveLength(1)
      const next = page.elementLocator(list).getByRole('gridcell', {
        name: 'ret.pop.r3 if stack is number -> r3 := stack, stack := _, move stack L, goto ret.pop.r2',
        exact: true,
      })
      expect(next.elements()).toHaveLength(1)
      if (form === 'split') {
        const last = page
          .elementLocator(list)
          .getByRole('gridcell', { name: 'move stack L goto ret.pop.r3', exact: true })
        expect(last.elements(), 'a further line is said as it reads').toHaveLength(1)
      }
      // A STATE'S SECOND RULE IS SAID WITHOUT THE NAME.
      list.scrollTop = 0
      list.dispatchEvent(new Event('scroll'))
      const labels: (string | null)[] = []
      await everyRow(list, (row) => labels.push(cellOf(row).ariaLabel))
      const wanted = sum.program.states.flatMap((s) =>
        s.rules.map((r, i) => `${i === 0 ? `${s.name} ` : ''}${'text' in r ? r.text : ''}`),
      )
      expect(labels.filter((l) => l !== null).map((l) => l?.replace('fires next ', ''))).toEqual(wanted)
    },
  )

  it.each(['compact', 'split'] as const)('leave an accepting state its name and that it accepts, %s', async (form) => {
    const { list } = view(sum.program, 744, form)
    const accepts: string[] = []
    let at = 0
    await everyRow(list, (row) => {
      const { content } = getComputedStyle(cellOf(row), '::after')
      if (content === 'none') return
      accepts.push(`${reads(row)}${content}`)
      at = indexOf(row)
    })
    expect(accepts).toEqual(['halt" · accept"'])
    list.scrollTop = at * ROW_HEIGHT
    await frames()
    const halt = rowsIn(list).find((row) => indexOf(row) === at) as HTMLElement
    await userEvent.hover(halt, { position: { x: 12, y: 12 } })
    expect(halt.outerHTML, 'whole, so no tooltip').not.toContain('title=')
  })
})

describe('the mark on a symbolic machine’s current state', () => {
  /** Each way a line is laid out, in columns or its parts one after another, at a width that has it. */
  const PLACES = [
    { form: 'compact', width: 744 },
    { form: 'compact', width: 390 },
    { form: 'split', width: 744 },
    { form: 'split', width: 390 },
  ] as const
  const FORMS = ['compact', 'split'] as const
  const CLEAR = 'rgba(0, 0, 0, 0)'
  const look = (el: Element) => getComputedStyle(el)
  const nameOn = (row: HTMLElement) => row.querySelector<HTMLElement>('.rule-name > .row-name')
  const marked = (list: HTMLElement, mark: string) => rowsIn(list).filter((row) => row.classList.contains(mark))
  /** The colour `value` computes to in `list`. */
  const colourIn = (list: HTMLElement, value: string) => {
    const probe = document.createElement('span')
    probe.style.color = value
    list.append(probe)
    const { color } = look(probe)
    probe.remove()
    return color
  }
  const tint = (list: HTMLElement) => colourIn(list, 'color-mix(in oklab, var(--accent) 9%, var(--bg))')
  const expectStrong = (list: HTMLElement, name: HTMLElement | null) => {
    if (name === null) throw new Error('no name to mark')
    const ground = colourIn(list, 'color-mix(in oklab, var(--accent) 26%, var(--bg))')
    expect(look(name).backgroundColor).toBe(ground)
    expect(look(name).boxShadow).toBe(`${ground} 0px 0px 0px 2px`)
    expect(look(name).color).toBe(colourIn(list, 'color-mix(in oklab, var(--fg) 85%, CanvasText)'))
  }
  /** The run's first frame that passes `test`. */
  const frameWhere = (test: (state: TmState, name: string) => boolean): TmState => {
    const found = sum.states.find((s) => test(s, sum.program.states[s.state]?.name ?? ''))
    if (found === undefined) throw new Error('precondition: no such step')
    return found
  }
  /** A step about to fire a rule after its state's first, so on no line with a name. */
  const further = () => frameWhere((s) => (s.rule ?? 0) > 0)
  /** Where the text of each part of `row` starts, from the row's left edge. */
  const texts = (row: HTMLElement) =>
    partsOf(row).map((el) => {
      const range = document.createRange()
      range.selectNodeContents(el)
      return range.getBoundingClientRect().left - row.getBoundingClientRect().left
    })

  it.each(PLACES)(
    'is round its name alone, cut at no side, and moves no text, $form at $width px',
    async ({ form, width }) => {
      const { list, show } = view(sum.program, width, form, 3200)
      const state = frameWhere((_, name) => name === 'ret.pop.r4')
      const first = new StateIndex(sum.program, form).rowOfState(state.state)
      const line = () => rowsIn(list).find((row) => indexOf(row) === first) as HTMLElement
      await show(frameWhere((s) => s.state !== state.state))
      expect(line().classList.contains('is-current'), 'precondition: not marked yet').toBe(false)
      const before = texts(line())
      await show(state)
      const row = line()
      const name = nameOn(row) as HTMLElement
      expectStrong(list, name)
      expect(look(row).backgroundColor, 'its rule fires next, so its line has the tint').toBe(tint(list))
      const grounds = [...list.querySelectorAll('.state-cell *')].filter((el) => look(el).backgroundColor !== CLEAR)
      expect(grounds).toEqual([name])
      expect(texts(row)).toEqual(before)
      const { borderLeftWidth, paddingLeft } = look(row)
      const start = Number.parseFloat(borderLeftWidth) + Number.parseFloat(paddingLeft)
      expect(texts(row)[0], 'at the row’s own padding').toBeCloseTo(start, 2)
      const own = name.getBoundingClientRect()
      for (const box of [name.parentElement as HTMLElement, cellOf(row)]) {
        const clip = box.getBoundingClientRect()
        const room = [own.left - clip.left, clip.right - own.right, own.top - clip.top, clip.bottom - own.bottom]
        for (const [side, each] of ['left', 'right', 'top', 'bottom'].map((s, i) => [s, room[i]] as const)) {
          expect(each, `the room at its ${side} in ${box.className}`).toBeGreaterThan(1.95)
        }
      }
    },
  )

  it.each(FORMS)('leaves a next rule’s lines with no name the tint alone, %s', async (form) => {
    const { list, show } = view(sum.program, 744, form, 3200)
    const bare = () => {
      const rows = marked(list, 'is-next').filter((row) => nameOn(row) === null)
      for (const row of rows) {
        expect(row.querySelector('.row-name')).toBeNull()
        expect(look(row).backgroundColor).toBe(tint(list))
        expect(look(row).boxShadow).toBe('none')
        expect(look(row).outlineStyle).toBe('none')
      }
      return rows.length
    }
    await show(further())
    const current = marked(list, 'is-current')[0] as HTMLElement
    expect(look(current).backgroundColor).toBe(CLEAR)
    expectStrong(list, nameOn(current))
    expect(bare()).toBe(marked(list, 'is-next').length)
    expect(bare(), 'precondition').toBeGreaterThan(0)
    await show(frameWhere((_, name) => name === 'ret.pop.r4'))
    expect(bare(), 'the lines below the state’s, one for each further part').toBe(form === 'split' ? 3 : 0)
  })

  it.each(PLACES)('is on the name of a state with no rule, where a run halts, $form at $width px', async (place) => {
    const { list, show } = view(sum.program, place.width, place.form, 3200)
    const state = frameWhere((_, name) => name === 'halt')
    expect(state.rule, 'precondition: no rule to run next').toBeNull()
    const at = new StateIndex(sum.program, place.form).rowOfState(state.state)
    const line = () => rowsIn(list).find((row) => indexOf(row) === at) as HTMLElement
    await show(sum.states[0])
    const before = texts(line())
    await show(state)
    const row = line()
    const name = nameOn(row) as HTMLElement
    expect(marked(list, 'is-current')).toEqual([row])
    expect(marked(list, 'is-next')).toEqual([])
    expectStrong(list, name)
    expect(look(row).backgroundColor, 'no tint').toBe(CLEAR)
    expect(texts(row)).toEqual(before)
    const room = name.getBoundingClientRect().left - cellOf(row).getBoundingClientRect().left
    expect(room, 'the room at its left in the cell, which clips').toBeGreaterThan(1.95)
  })

  it.for(FORMS)('is an outline in forced colours, round the row where it has no name, %s', async (form, ctx) => {
    chromiumOnly(ctx, 'forced colours are CDP’s Emulation.setEmulatedMedia, which only Chromium has')
    await cdp().send('Emulation.setEmulatedMedia', { features: [{ name: 'forced-colors', value: 'active' }] })
    try {
      expect(matchMedia('(forced-colors: active)').matches, 'precondition: forced colours').toBe(true)
      const { list, show } = view(sum.program, 744, form, 3200)
      const outline = (el: Element) => [look(el).outlineStyle, look(el).outlineWidth, look(el).outlineOffset]
      await show(further())
      const current = marked(list, 'is-current')[0] as HTMLElement
      expect(outline(nameOn(current) as HTMLElement)).toEqual(['solid', '1px', '1px'])
      expect(look(current).outlineStyle).toBe('none')
      for (const row of marked(list, 'is-next')) expect(outline(row)).toEqual(['solid', '1px', '-1px'])
      await show(frameWhere((_, name) => name === 'ret.pop.r4'))
      const both = marked(list, 'is-next')[0] as HTMLElement
      expect(outline(nameOn(both) as HTMLElement), 'the name of a line both current and next').toEqual([
        'solid',
        '1px',
        '1px',
      ])
      expect(look(both).outlineStyle, 'and nothing round that line').toBe('none')
    } finally {
      await cdp().send('Emulation.setEmulatedMedia', { features: [] })
    }
  })

  it.each(FORMS)('is not on a state only linked and focused, whose name is underlined, %s', async (form) => {
    const { pane, list, show } = view(sum.program, 744, form, 3200)
    const { state } = frameWhere((_, name) => name === 'ret.pop.r4')
    pane.setLink([state], false)
    pane.setFocus([state])
    await show(frameWhere((s) => s.state !== state))
    const [row] = marked(list, 'is-focus')
    const name = row === undefined ? null : nameOn(row)
    if (row === undefined || name === null) throw new Error('no focused name')
    expect(look(name).textDecorationLine).toBe('underline')
    expect(look(name).textDecorationColor).toBe(colourIn(list, 'var(--tok-operator)'))
    expect(look(name).backgroundColor).toBe(CLEAR)
    expect(look(row).backgroundColor, 'the pin’s own ground shows').toBe(colourIn(list, 'var(--link-bg)'))
    expect(look(row).borderLeftStyle).toBe('dashed')
  })

  it.each(FORMS)('keeps the ellipsis of a name cut short, and its tooltip, %s', async (form) => {
    const { list, show } = view(sum.program, 154, form)
    const length = (s: TmState) => sum.program.states[s.state]?.name.length ?? 0
    await show(sum.states.reduce((most, s) => (length(s) > length(most) ? s : most)))
    const row = marked(list, 'is-current')[0] as HTMLElement
    const name = nameOn(row) as HTMLElement
    const column = name.parentElement as HTMLElement
    expectStrong(list, name)
    expect(whole(column), 'precondition: cut').toBe(false)
    expect([look(column).textOverflow, look(column).overflowX]).toEqual(['ellipsis', 'hidden'])
    // AN INLINE NAME IS WHAT THE COLUMN'S ELLIPSIS CAN CUT A CHARACTER AT A TIME: a box of its own would go whole.
    expect(look(name).display).toBe('inline')
    await userEvent.hover(name, { position: { x: 4, y: 8 } })
    expect(cellOf(row).title).toBe(reads(row))
  })

  it('takes none of the five characters a narrow compact line keeps for a name', async () => {
    const { list } = view(sum.program, 390, 'compact', 3200)
    await frames()
    const column = partsOf(rowsIn(list).find((row) => nameOn(row) === null) as HTMLElement)[0] as HTMLElement
    const { width, paddingLeft, paddingRight } = look(column)
    const room = Number.parseFloat(width) - Number.parseFloat(paddingLeft) - Number.parseFloat(paddingRight)
    expect(room / chOf(list)).toBeCloseTo(5, 1)
  })
})

describe('following a symbolic machine', () => {
  const FORMS = ['compact', 'split'] as const
  /** map-fold.rxml, and its frames at `ret.dispatch`, whose rules are one for each place a function returns to. */
  let returns: Run
  beforeAll(() => {
    returns = run('map-fold', 'redextape_ml', Number.POSITIVE_INFINITY, 'ret.dispatch')
  })

  /** `program`'s list, `height` px high, and a `draw` that says where a frame's state, its next rule and the end are. */
  const at = async (program: TmProgram, form: RuleForm, height: number) => {
    const { host, list, show } = view(program, 744, form)
    list.style.cssText = `flex: none; min-height: 0; height: ${height}px`
    await frames()
    expect(list.clientHeight, 'precondition').toBe(height)
    const index = new StateIndex(program, form)
    const marked = (mark: string) => rowsIn(list).filter((row) => row.classList.contains(mark))
    /** How far the middle of the rows `first` to `last` is from the box's. */
    const off = (first: number, last: number) =>
      Math.abs(((first + last + 1) * ROW_HEIGHT) / 2 - (list.scrollTop + height / 2))
    const draw = async (frame: TmState) => {
      await show(frame)
      expect(follows(host)).toBe('true')
      const next = frame.rule === null ? null : index.rowsOfRule(frame.state, frame.rule)
      return { first: index.rowOfState(frame.state), next, count: index.rowCount }
    }
    return { list, marked, off, draw }
  }

  it.each(FORMS)('keeps the rule about to fire in sight at every return, in a low list, %s', async (form) => {
    const { list, marked, off, draw } = await at(returns.program, form, 187)
    let far = 0
    for (const frame of returns.states) {
      const said = `step ${frame.step}, rule ${frame.rule}`
      const { first, next } = await draw(frame)
      if (next === null) throw new Error(`${said}: nothing fires`)
      const rule = marked('is-next')
      expect(rule, said).toHaveLength(next.last - next.first + 1)
      expect(
        rule.every((row) => inSight(list, row)),
        said,
      ).toBe(true)
      const fits = (next.last - first + 1) * ROW_HEIGHT <= 187
      if (fits) expect(inSight(list, marked('is-current')[0]), `${said}: the state's line too`).toBe(true)
      else far += 1
      expect(off(fits ? first : next.first, next.last), `${said}: centred`).toBeLessThanOrEqual(1)
    }
    expect(far, 'precondition: rules too far down for the state’s line').toBeGreaterThan(5)
  })

  it.each(FORMS)('keeps the state’s line in sight with the rule where both fit, %s', async (form) => {
    const last = returns.states.reduce((far, frame) => ((frame.rule ?? 0) > (far.rule ?? 0) ? frame : far))
    expect(last.rule, 'precondition: a rule far down').toBeGreaterThan(9)
    const block = new StateIndex(returns.program, form).rowsOfRule(last.state, last.rule ?? 0)?.last ?? 0
    const rows = block - new StateIndex(returns.program, form).rowOfState(last.state) + 1
    const { list, marked, off, draw } = await at(returns.program, form, rows * ROW_HEIGHT)
    const { first, next } = await draw(last)
    expect(inSight(list, marked('is-current')[0])).toBe(true)
    expect(inSight(list, marked('is-next').at(-1))).toBe(true)
    expect(off(first, next?.last ?? 0)).toBeLessThanOrEqual(1)
  })

  it('has a rule’s first line in sight where the rule is taller than the list', async () => {
    const { program } = returns
    const index = new StateIndex(program, 'split')
    const lines = (s: number, r: number) => {
      const rows = index.rowsOfRule(s, r)
      return rows === null ? 0 : rows.last - rows.first + 1
    }
    const { state, rule, tall } = program.states
      .flatMap(({ rules }, state) => rules.map((_, rule) => ({ state, rule, tall: lines(state, rule) })))
      .filter(({ rule }) => rule > 0)
      .reduce((most, each) => (each.tall > most.tall ? each : most))
    expect(tall, 'precondition').toBeGreaterThan(2)
    const { list, marked, draw } = await at(program, 'split', (tall - 1) * ROW_HEIGHT)
    await draw({ ...(returns.states[0] as TmState), state, rule })
    expect(inSight(list, marked('is-next')[0])).toBe(true)
  })

  it.each(FORMS)('centres the first line of a state with one rule or none, %s', async (form) => {
    const { program, states } = returns
    const parts = (s: number) => program.states[s]?.rules.map((r) => ('parts' in r ? r.parts.length : 0)) ?? []
    const ones = program.states.flatMap((s, i) => (s.rules.length === 1 ? [i] : []))
    const longest = ones.reduce((most, s) => ((parts(s)[0] ?? 0) > (parts(most)[0] ?? 0) ? s : most))
    expect(parts(longest)[0], 'precondition').toBeGreaterThan(3)
    const { list, draw } = await at(program, form, 187)
    for (const [state, rule] of [
      [longest, 0],
      [program.states.findIndex((s) => s.accept), null],
    ] as const) {
      const { first, count } = await draw({ ...(states[0] as TmState), state, rule })
      expect(Math.abs(list.scrollTop - centredScrollTop(first, ROW_HEIGHT, 187, count * ROW_HEIGHT))).toBeLessThan(1)
    }
  })

  it('leaves a unary or binary machine’s list centred on the state, however many rules it has', async () => {
    const many = Array.from({ length: 30 }, () => 0)
    const program = { ...COMPILED, states: [cellState('a', 0, ...many), cellState('b', 1, ...many)] }
    const { host, list, show } = view(program, 744)
    list.style.flex = 'none'
    list.style.height = '187px'
    await frames()
    await show({ ...tmFrame(1, 3, '0'), rule: 20 })
    expect(follows(host)).toBe('true')
    expect(Math.abs(list.scrollTop - centredScrollTop(31, ROW_HEIGHT, 187, 62 * ROW_HEIGHT))).toBeLessThan(1)
  })
})

describe('the switch between compact and split', () => {
  const item = (host: HTMLElement) => menuOf(moreOf(host)).querySelector<HTMLButtonElement>('button.tm-compact')
  /** The switch made while the rules' panel is closed, after `first`, and the panel open again. */
  const switchClosed = async (host: HTMLElement, first?: () => unknown) => {
    const toggle = host.querySelector('[data-panel="rules"] .panel-toggle') as HTMLElement
    toggle.click()
    await frames()
    expect(host.querySelector('.state-table')?.clientHeight, 'precondition: closed').toBe(0)
    await first?.()
    await pick(host, 'tm-compact')
    await userEvent.keyboard('{Escape}')
    toggle.click()
    await frames()
    await frames()
  }
  const marked = (list: HTMLElement, mark: string) => rowsIn(list).filter((row) => row.classList.contains(mark))
  /** The state whose line is in the middle of `list`'s box. */
  const middle = (list: HTMLElement) => {
    const box = list.getBoundingClientRect()
    const at = document.elementFromPoint(box.left + 40, box.top + list.clientHeight / 2)
    const row = at?.closest<HTMLElement>('.state-row')
    if (row == null) throw new Error('no row in the middle')
    let named = row
    while (named.querySelector('.rule-name')?.textContent === '') named = named.previousElementSibling as HTMLElement
    return named.querySelector('.rule-name')?.textContent
  }
  const BOTH = [
    { from: 'compact', to: 'split', rows: '108' },
    { from: 'split', to: 'compact', rows: '54' },
  ] as const

  it('is a check in the view’s menu, compact until it is changed, and reports each change', async () => {
    const { host, list, tmDisplay } = view(sum.program, 744)
    expect(list.getAttribute('aria-rowcount')).toBe('54')
    expect(tmDisplay).not.toHaveBeenCalled()
    await pick(host, 'tm-compact')
    expect(item(host)?.textContent).toBe('compact')
    expect(item(host)?.getAttribute('aria-checked')).toBe('false')
    expect(list.getAttribute('aria-rowcount')).toBe('108')
    expect(tmDisplay).toHaveBeenLastCalledWith({ ...DEFAULT_TM_DISPLAY, rules: 'split' })
    await userEvent.click(item(host) as HTMLElement)
    expect(item(host)?.getAttribute('aria-checked')).toBe('true')
    expect(list.getAttribute('aria-rowcount')).toBe('54')
    expect(tmDisplay).toHaveBeenLastCalledWith({ ...DEFAULT_TM_DISPLAY, rules: 'compact' })
  })

  it('keeps the current state in sight and the list following, at every step of the run', async () => {
    const { host, list, show } = view(sum.program, 744, undefined, 620)
    const current = () => rowsIn(list).find((row) => row.classList.contains('is-current'))
    const last = sum.states.length - 1
    for (const step of [0, 20, 40, 60, 80, last - 7, last]) {
      await show(sum.states[step])
      for (const rows of ['108', '54']) {
        await userEvent.click(moreOf(host))
        await userEvent.click(item(host) as HTMLElement)
        await userEvent.keyboard('{Escape}')
        await frames()
        expect(list.getAttribute('aria-rowcount'), `precondition: step ${step}`).toBe(rows)
        expect(inSight(list, current()), `step ${step}, ${rows} rows`).toBe(true)
        expect(follows(host), `step ${step}, ${rows} rows`).toBe('true')
      }
    }
  }, 60_000)

  it.each(BOTH)('with the panel closed, still follows, $from to $to', async ({ from, rows }) => {
    const { host, list, show } = view(sum.program, 744, from, 620)
    // THE LOWEST STATE OF THE RUN, where the shorter list has less to scroll and the browser clamps it.
    await show(sum.states.reduce((low, state) => (state.state > low.state ? state : low)))
    expect(list.scrollTop + list.clientHeight, 'precondition: at the end').toBeGreaterThan(list.scrollHeight - 30)
    await switchClosed(host)
    expect(list.getAttribute('aria-rowcount')).toBe(rows)
    expect(inSight(list, marked(list, 'is-current')[0])).toBe(true)
    expect(follows(host)).toBe('true')
  })

  it.each(BOTH)(
    'with the panel closed, keeps a link’s rows in sight until the run moves, $from to $to',
    async (way) => {
      // THE LAST STATE IS WHERE THE LIST'S END KEEPS THE LINK FROM THE BOX'S MIDDLE.
      for (const far of [sum.program.states.findIndex((s) => s.name === 'ret.pop.r4'), sum.program.states.length - 1]) {
        for (const linkedClosed of [false, true]) {
          const { host, pane, list, show } = view(sum.program, 744, way.from, 620)
          await show(sum.states[0])
          const link = () => pane.setLink([far], true)
          if (!linkedClosed) link()
          await frames()
          const said = `${sum.program.states[far]?.name}, linked with the panel ${linkedClosed ? 'closed' : 'open'}`
          expect(marked(list, 'is-linked').length > 0, `precondition: ${said}`).toBe(!linkedClosed)
          await switchClosed(host, linkedClosed ? link : undefined)
          expect(list.getAttribute('aria-rowcount')).toBe(way.rows)
          expect(inSight(list, marked(list, 'is-linked')[0]), said).toBe(true)
          expect(marked(list, 'is-linked')[0]?.querySelector('.rule-name')?.textContent).toBe(
            sum.program.states[far]?.name,
          )
          expect(follows(host), said).toBe('true')
          await show(sum.states[1])
          expect(inSight(list, marked(list, 'is-current')[0]), `${said}, a step later`).toBe(true)
          host.remove()
        }
      }
    },
  )

  it.each(BOTH)('with the panel closed, stays where the user scrolled, $from to $to', async ({ from, rows }) => {
    const { host, list, show } = view(sum.program, 744, from, 620)
    await show(sum.states[0])
    list.scrollTop = (Number(list.getAttribute('aria-rowcount')) / 2) * ROW_HEIGHT
    await frames()
    expect(follows(host), 'precondition: the scroll detached it').toBe('false')
    const was = middle(list)
    await switchClosed(host)
    expect(list.getAttribute('aria-rowcount')).toBe(rows)
    expect(middle(list)).toBe(was)
    expect(follows(host)).toBe('false')
    await switchClosed(host, async () => {
      await pick(host, 'tm-compact')
      await userEvent.keyboard('{Escape}')
    })
    expect(list.getAttribute('aria-rowcount'), 'switched there and back').toBe(rows)
    expect(middle(list)).toBe(was)
  })

  it.each(BOTH)('keeps a link in sight at the list’s end, $from to $to and back', async ({ from }) => {
    const { host, pane, list, show } = view(sum.program, 744, from, 620)
    await show(sum.states[0])
    pane.setLink([sum.program.states.length - 1], true)
    await frames()
    for (const way of ['there', 'back']) {
      await pick(host, 'tm-compact')
      await userEvent.keyboard('{Escape}')
      await frames()
      expect(inSight(list, marked(list, 'is-linked')[0]), way).toBe(true)
    }
  })

  // A LINK CAN NAME THOUSANDS OF STATES, in no order of theirs, and every pin and every row clicked comes this way.
  it('scrolls to the first of a link’s rows without sorting them', async () => {
    const { pane, list } = view(sum.program, 744, undefined, 620)
    const index = new StateIndex(sum.program)
    const first = index.rowOfState(20)
    const linked = Array.from({ length: sum.program.states.length - 20 }, (_, i) => 20 + i).reverse()
    await frames()
    const sort = vi.spyOn(Array.prototype, 'sort')
    let sorted: number[]
    try {
      pane.setLink(linked, true)
      sorted = sort.mock.contexts.map((array) => (array as unknown[]).length)
    } finally {
      sort.mockRestore()
    }
    expect(sorted, 'sorted as many as the link has rows').not.toContain(index.rowCount - first)
    const top = centredScrollTop(first, ROW_HEIGHT, list.clientHeight, index.rowCount * ROW_HEIGHT)
    expect(top, 'precondition: the first row is below the top').toBeGreaterThan(0)
    expect(list.scrollTop).toBe(top)
  })

  it('keeps a link’s rows marked and in sight, and what the user scrolled to', async () => {
    const { host, pane, list, show } = view(sum.program, 744, undefined, 620)
    await show(sum.states[0])
    const far = sum.program.states.findIndex((s) => s.name === 'ret.pop.r4')
    pane.setLink([far], true)
    pane.setFocus([far])
    await frames()
    const linked = () => rowsIn(list).filter((row) => row.classList.contains('is-linked'))
    expect(inSight(list, linked()[0]), 'precondition: parked on the link').toBe(true)
    await pick(host, 'tm-compact')
    await frames()
    expect(linked()).toHaveLength(4)
    expect(inSight(list, linked()[0])).toBe(true)
    expect(rowsIn(list).filter((row) => row.classList.contains('is-focus'))).toEqual([linked()[0]])
    await userEvent.keyboard('{Escape}')

    list.scrollTop = 40 * ROW_HEIGHT
    await frames()
    expect(follows(host), 'precondition: the scroll detached it').toBe('false')
    const was = middle(list)
    const active = () => rowsIn(list).find((row) => row.classList.contains('is-active')) as HTMLElement
    rowsIn(list)
      .find((row) => row.querySelector('.rule-name')?.textContent === was)
      ?.click()
    expect(active().querySelector('.rule-name')?.textContent, 'precondition: the row clicked is active').toBe(was)
    await pick(host, 'tm-compact')
    await frames()
    expect(middle(list)).toBe(was)
    expect(active().querySelector('.rule-name')?.textContent, 'the active row is the same state’s').toBe(was)
    expect(follows(host)).toBe('false')
  })
})
