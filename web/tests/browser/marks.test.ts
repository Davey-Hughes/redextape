import { afterEach, describe, expect, it } from 'vitest'
import { cdp } from 'vitest/browser'
import { contrastRatio } from '../../src/contrast'
import { PALETTE_IDS } from '../../src/palettes'
import { applySkin, DEFAULT_STYLE } from '../../src/skin'
import { chromiumOnly } from './engine'

/** Build `html` inside a fresh container and return the element matching `selector`. */
function mount(html: string, selector: string): HTMLElement {
  const box = document.createElement('div')
  box.className = 'marks-fixture'
  box.innerHTML = html
  document.body.append(box)
  const el = box.querySelector<HTMLElement>(selector)
  if (el === null) throw new Error(`no ${selector}`)
  return el
}

/**
 * Whether a computed `box-shadow` list holds an inset shadow along the bottom edge (no horizontal offset,
 * a negative vertical one) — the shape an underline mark draws with a shadow.
 */
function hasBottomEdge(boxShadow: string): boolean {
  return boxShadow.split(/,(?![^(]*\))/).some((entry) => {
    const [x, y] = [...entry.replace(/[a-z-]+\([^)]*\)/g, '').matchAll(/(-?[\d.]+)px/g)].map((m) => Number(m[1]))
    return entry.includes('inset') && x === 0 && y !== undefined && y < 0
  })
}

/** One pixel, to read back a computed colour as the page draws it. */
const pixel = (() => {
  const canvas = document.createElement('canvas')
  canvas.width = 1
  canvas.height = 1
  return canvas.getContext('2d', { willReadFrequently: true }) as CanvasRenderingContext2D
})()

/** The computed `colours`, each drawn over the ones before it, as the opaque `#rrggbb` they make. */
function drawnHex(...colours: string[]): string {
  pixel.clearRect(0, 0, 1, 1)
  for (const colour of colours) {
    // A colour the canvas cannot read leaves the last fill in place, which would be measured as if it were drawn.
    pixel.fillStyle = '#010203'
    pixel.fillStyle = colour
    if (pixel.fillStyle === '#010203') throw new Error(`a colour the canvas does not read: ${colour}`)
    pixel.fillRect(0, 0, 1, 1)
  }
  const [r = 0, g = 0, b = 0, alpha = 0] = pixel.getImageData(0, 0, 1, 1).data
  if (alpha !== 255) throw new Error(`not an opaque colour: ${colours.join(' under ')}`)
  return `#${[r, g, b].map((c) => c.toString(16).padStart(2, '0')).join('')}`
}

afterEach(() => {
  for (const el of document.querySelectorAll('.marks-fixture')) el.remove()
})

/**
 * The rows a view's name marks are drawn on, in the DOM the view builds: the row's class, the classes that say it runs
 * next, its cell's class, its name's, and what the cell holds round the name. **AN LLVM LABEL IS A TOKEN TOO**, the one
 * name with a colour and a weight of its own for the marks to win over.
 */
const VIEWS = [
  {
    id: 'state',
    row: 'state-row',
    next: 'is-next',
    cell: 'state-cell',
    name: 'row-name',
    holds: (name: string) => name,
  },
  {
    id: 'program',
    row: 'program-row',
    next: 'is-current',
    cell: 'program-cell',
    name: 'row-name',
    holds: (name: string) => `<span class="program-name">${name}</span><span class="program-text">mov r0, a0</span>`,
  },
  {
    id: 'rxm',
    row: 'rxm-row',
    next: 'is-next',
    cell: 'rxm-cell',
    name: 'row-name',
    holds: (name: string) => `<span class="rxm-pc">${name}</span><b class="rxm-mnemonic">mov</b> r0, a0`,
  },
  {
    id: 'clif',
    row: 'clif-row',
    next: 'is-next',
    cell: 'clif-cell',
    name: 'row-name',
    holds: (name: string) => `<span class="rxm-pc">${name}</span> <span class="clif-line">v8 = iadd v0, v7</span>`,
  },
  {
    id: 'asm',
    row: 'asm-row',
    next: 'is-next',
    cell: 'asm-cell',
    name: 'row-name',
    holds: (name: string) =>
      `<span class="mc-offset">0029</span><span class="rxm-pc">${name}</span><span class="mc-instr">movq</span>`,
  },
  {
    id: 'llvm',
    row: 'clif-row',
    next: 'is-current is-next',
    cell: 'clif-cell',
    name: 'listing-tok-sym row-name',
    holds: (name: string) => `<span class="llvm-line">${name}<span class="listing-tok-punct">:</span></span>`,
  },
] as const

type RowView = (typeof VIEWS)[number]

const viewOf = (id: RowView['id']): RowView => VIEWS.find((v) => v.id === id) as RowView

/** The views whose rows the running focus marks, which the program diagram's are not. */
const FOCUSED = VIEWS.filter((v) => v.id !== 'program')
/**
 * The views where a row that runs next can have no name: a program row is an instruction's or a runtime part's, and an
 * llvm row that runs next is a block's label.
 */
const UNNAMED = FOCUSED.filter((v) => v.id !== 'llvm')

/**
 * The state diagram's boxes that take the strong mark whole, each a name's size, as `state-diagram.ts` builds them. **THE
 * RUNTIME BOX HOLDS THE LONGEST NAME AND COUNT THE EXAMPLES GIVE ONE**, at a width that does not follow its text, and
 * every child it can have, since some have a colour of their own.
 */
const BOXES = [
  {
    id: 'runtime box',
    cls: 'program-box',
    holds:
      '<span>bpr187</span><span class="program-count">2520</span><span class="program-warn" role="img" aria-label="reaches overflow">⚠</span>',
  },
  { id: 'local node', cls: 'local-node', holds: 'bpf31.l2.r1.rw0' },
] as const

/** One of the state diagram's boxes with the classes `marks`. */
const boxOf = (box: (typeof BOXES)[number], marks: string) =>
  mount(
    `<div class="state-diagram"><button type="button" class="${box.cls} ${marks}">${box.holds}</button></div>`,
    `.${box.cls}`,
  )

const CLEAR = 'rgba(0, 0, 0, 0)'
/** How far the strong mark's ground reaches round the name, and the outline that stands in for it in forced colours. */
const GROUND_REACH = 2

/** A row of `view` with the classes `marks`, named `name` or with no name, in a box `width` wide. */
function rowOf(view: RowView, marks: string, name: string | null = 'pc9', width = '40rem') {
  const held = view.holds(name === null ? '' : `<span class="${view.name}">${name}</span>`)
  const row = mount(`<div class="${view.row} ${marks}"><div class="${view.cell}">${held}</div></div>`, `.${view.row}`)
  ;(row.parentElement as HTMLElement).style.width = width
  return { row, cell: row.firstElementChild as HTMLElement, name: row.querySelector('.row-name') as HTMLElement }
}

/** An llvm line that opens a `cont` block, in a row with the classes `marks`. */
const llvmRowOf = (marks: string) => rowOf(viewOf('llvm'), marks, 'cont')

const look = (el: Element) => getComputedStyle(el)

/** The colour `value` computes to in the page. */
const colourOf = (value: string) => look(mount(`<span style="color: ${value}"></span>`, 'span')).color

/** The ground of a row that runs next. */
const tint = () => colourOf('color-mix(in oklab, var(--accent) 9%, var(--bg))')
/** The strong mark's ground. */
const strongGround = () => colourOf('color-mix(in oklab, var(--accent) 26%, var(--bg))')
/** The text of a marked name, on the strong mark's ground or over the running focus's line. */
const markedText = () => colourOf('color-mix(in oklab, var(--fg) 85%, CanvasText)')

function expectStrong(name: HTMLElement): void {
  const ground = strongGround()
  expect(look(name).backgroundColor, 'the ground behind the name').toBe(ground)
  expect(look(name).boxShadow, 'the ground round it, and nothing else').toBe(`${ground} 0px 0px 0px ${GROUND_REACH}px`)
  expect(look(name).color).toBe(markedText())
  expect(look(name).fontWeight).toBe('600')
}

function expectPlain(name: HTMLElement): void {
  expect(look(name).backgroundColor, 'no ground behind the name').toBe(CLEAR)
  expect(look(name).boxShadow, 'no ground round it').toBe('none')
}

function expectUnderlined(name: HTMLElement): void {
  expect(look(name).textDecorationLine).toBe('underline')
  expect(look(name).textDecorationStyle).toBe('solid')
  expect(look(name).textDecorationThickness).toBe('2px')
}

describe('a row’s marks are drawn on its name', () => {
  it.each(VIEWS)('tints a next $id row and marks its name alone', (view) => {
    const plain = rowOf(view, '')
    const next = rowOf(view, view.next)
    expect(look(next.row).outlineStyle).toBe('none')
    expect(look(next.row).boxShadow).toBe('none')
    expect(look(next.row).backgroundColor).toBe(tint())
    expect(look(plain.row).backgroundColor).toBe(CLEAR)
    expectStrong(next.name)
    expectPlain(plain.name)
  })

  it.each(UNNAMED)('gives a next $id row with no name the tint alone', (view) => {
    const { row } = rowOf(view, view.next, null)
    expect(look(row).backgroundColor).toBe(tint())
    expect(look(row).boxShadow).toBe('none')
    expect(look(row).outlineStyle).toBe('none')
  })

  it('marks a current state’s name and leaves its row plain', () => {
    const { row, name } = rowOf(viewOf('state'), 'is-state is-current')
    expect(look(row).backgroundColor).toBe(CLEAR)
    expect(look(row).boxShadow).toBe('none')
    expectStrong(name)
  })

  it('tints an llvm line that is current and not next, and marks no name on it', () => {
    const { row, name } = llvmRowOf('is-current')
    expect(look(row).backgroundColor, 'the tint of the line that runs next').toBe(tint())
    expect(look(row).boxShadow).toBe('none')
    expectPlain(name)
  })

  it.each(FOCUSED)('underlines a focused name in a $id row and fills nothing', (view) => {
    const { row, name } = rowOf(view, 'is-focus')
    expectUnderlined(name)
    expect(look(name).textDecorationColor).toBe(colourOf('var(--tok-operator)'))
    expect(look(name).textDecorationSkipInk, 'whole under a descender').toBe('none')
    expect(look(name).color).toBe(markedText())
    expect(look(name).fontWeight).toBe('600')
    expectPlain(name)
    expect(look(row).backgroundColor).toBe(CLEAR)
  })

  it.each(FOCUSED)('gives a $id row that runs next the blue mark and not the green', (view) => {
    const { name } = rowOf(view, `${view.next} is-focus`)
    expect(look(name).textDecorationLine).toBe('none')
    expectStrong(name)
  })

  it('gives a current row in the running construct no green mark: a state its strong one, an llvm line its tint', () => {
    const state = rowOf(viewOf('state'), 'is-state is-current is-focus')
    expect(look(state.name).textDecorationLine).toBe('none')
    expectStrong(state.name)
    expect(look(state.row).backgroundColor).toBe(CLEAR)
    const line = llvmRowOf('is-current is-focus')
    expect(look(line.name).textDecorationLine).toBe('none')
    expectPlain(line.name)
    expect(look(line.row).backgroundColor).toBe(tint())
  })

  it.each(VIEWS)('shows a pinned $id row that runs next by the tint and the pin’s dashed edge', (view) => {
    const { row, name } = rowOf(view, `is-linked ${view.next}`)
    expect(look(row).backgroundColor).toBe(tint())
    expect(look(row).borderLeftStyle).toBe('dashed')
    expect(look(row).borderLeftColor).toBe(colourOf('var(--link-edge)'))
    expectStrong(name)
  })

  it.each(FOCUSED)('shows the pin under the focus on a $id row', (view) => {
    const pinned = rowOf(view, 'is-linked')
    const both = rowOf(view, 'is-linked is-focus')
    expect(look(pinned.row).backgroundColor, 'precondition: a pin has a ground').not.toBe(CLEAR)
    expect(look(both.row).backgroundColor).toBe(look(pinned.row).backgroundColor)
    expect(look(both.row).borderLeftStyle).toBe('dashed')
    expectUnderlined(both.name)
  })

  it.each(VIEWS)('does not cut the ground of a name in a $id row, nor move its text', (view) => {
    for (const text of ['pc9', 'pc100']) {
      for (const width of ['40rem', '3rem']) {
        const plain = rowOf(view, '', text, width)
        const next = rowOf(view, view.next, text, width)
        const at = `${text} in ${width}`
        const left = next.name.getBoundingClientRect().left
        const room = left - next.cell.getBoundingClientRect().left
        // An asm name's room is the offset's column, which the cell cannot take away: `asm-pane.test.ts` holds that.
        if (view.id !== 'asm') expect(room, `${at}: the room for the ground`).toBeGreaterThanOrEqual(GROUND_REACH)
        expect(left, `${at}: the name where it is unmarked`).toBe(plain.name.getBoundingClientRect().left)
        const s = look(next.row)
        const start =
          next.row.getBoundingClientRect().left +
          Number.parseFloat(s.borderLeftWidth) +
          Number.parseFloat(s.paddingLeft)
        const first = next.cell.firstElementChild as HTMLElement
        expect(first.getBoundingClientRect().left, `${at}: the text at the row’s own padding`).toBeCloseTo(start, 2)
      }
    }
  })

  it.each(FOCUSED)('still ends a $id row too long for its view in an ellipsis', (view) => {
    const { cell } = rowOf(view, view.next, 'pc100.push.r12', '3rem')
    expect(cell.scrollWidth, 'precondition: the text cut').toBeGreaterThan(cell.clientWidth)
    expect(look(cell).textOverflow).toBe('ellipsis')
    expect(look(cell).overflowX).toBe('hidden')
  })

  it.each(BOXES)('gives the current $id the strong mark over the whole box, and no ring or bar', (box) => {
    const el = boxOf(box, 'is-current')
    expect(look(el).backgroundColor).toBe(strongGround())
    expect(look(el).boxShadow).toBe('none')
    expect(look(el).color).toBe(markedText())
    expect(look(el).fontWeight).toBe('600')
  })

  it.each(BOXES)('shows a pinned $id that is current by the strong mark in the pin’s dashed border', (box) => {
    const el = boxOf(box, 'is-linked is-current')
    expect(look(el).backgroundColor).toBe(strongGround())
    expect(look(el).boxShadow).toBe('none')
    expect(look(el).borderStyle).toBe('dashed')
    expect(look(el).borderColor).toBe(colourOf('var(--link-edge)'))
  })

  it('keeps a current runtime box’s size and its text’s place, with the longest name and count whole in it', async () => {
    await Promise.all(['400', '600'].map((weight) => document.fonts.load(`${weight} 12px Hack`)))
    const [runtime] = BOXES
    const placed = (marks: string) => {
      const el = boxOf(runtime, marks)
      const box = el.getBoundingClientRect()
      const at = [...el.children].flatMap((c) => {
        const { left, right } = c.getBoundingClientRect()
        return [left - box.left, right - box.left]
      })
      return { size: [box.width, box.height], at }
    }
    const plain = placed('')
    const current = placed('is-current')
    expect(plain.at, 'precondition: both sides of the name, the count and the warning').toHaveLength(6)
    expect(current.size).toEqual(plain.size)
    for (const [k, x] of current.at.entries()) expect(x).toBeCloseTo(plain.at[k] as number, 1)
    // The warning stands in the room beside the count, so that room is measured on a box without one.
    const bare = boxOf(runtime, 'is-current')
    bare.querySelector('.program-warn')?.remove()
    const count = bare.lastElementChild as HTMLElement
    expect(count.className, 'precondition: the count last in the box').toBe('program-count')
    const room = bare.getBoundingClientRect().right - count.getBoundingClientRect().right
    expect(room, 'the count inside the box').toBeGreaterThan(0)
  })

  it('starts the current sub-steps five characters in, clear of the room a name’s ground takes', () => {
    const row = mount(
      '<div class="program-row is-steps"><div class="program-cell"><button class="program-show">show states</button></div></div>',
      '.program-row',
    )
    const probe = mount(
      '<div class="program-row"><span style="display: inline-block; width: 5ch"></span></div>',
      'span',
    )
    const chip = row.querySelector('.program-show') as HTMLElement
    expect(chip.getBoundingClientRect().left).toBeCloseTo(probe.getBoundingClientRect().right, 2)
  })

  it('keeps every mark in forced colours', async (ctx) => {
    chromiumOnly(ctx, 'forced colours are CDP’s Emulation.setEmulatedMedia, which only Chromium has')
    await cdp().send('Emulation.setEmulatedMedia', { features: [{ name: 'forced-colors', value: 'active' }] })
    const outlineOf = (el: HTMLElement) => {
      const s = look(el)
      return [s.outlineStyle, s.outlineWidth, s.outlineOffset]
    }
    try {
      expect(matchMedia('(forced-colors: active)').matches, 'precondition: forced colours').toBe(true)
      for (const view of VIEWS) {
        const next = rowOf(view, view.next)
        expect(outlineOf(next.name), `a next ${view.id} row’s name`).toEqual(['solid', '1px', '1px'])
        expect(look(next.row).outlineStyle, `a next ${view.id} row with a name`).toBe('none')
      }
      for (const view of UNNAMED) {
        const bare = rowOf(view, view.next, null)
        expect(outlineOf(bare.row), `a next ${view.id} row with no name`).toEqual(['solid', '1px', '-1px'])
      }
      for (const view of FOCUSED) {
        const focused = rowOf(view, 'is-focus')
        expectUnderlined(focused.name)
        expect(look(focused.name).outlineStyle, `a focused ${view.id} row’s name`).toBe('none')
      }
      const state = rowOf(viewOf('state'), 'is-state is-current')
      expect(outlineOf(state.name), 'the current state’s name').toEqual(['solid', '1px', '1px'])
      const cont = llvmRowOf('is-current')
      expect(look(cont.name).outlineStyle, 'a cont line’s name').toBe('none')
      expect(look(cont.row).outlineStyle, 'a cont line').toBe('none')
      const bare = rowOf(viewOf('llvm'), 'is-current', null)
      expect(look(bare.row).outlineStyle, 'a current llvm line with no name').toBe('none')
      const highlight = colourOf('Highlight')
      for (const box of BOXES) {
        expect(look(boxOf(box, '')).borderColor, `precondition: another ${box.id}`).not.toBe(highlight)
        expect(look(boxOf(box, 'is-current')).borderColor, `the current ${box.id}`).toBe(highlight)
        const both = boxOf(box, 'is-linked is-current')
        expect(look(both).borderColor, `the current ${box.id}, pinned`).toBe(highlight)
        expect(look(both).borderStyle, `the current ${box.id}, pinned`).toBe('dashed')
      }
    } finally {
      await cdp().send('Emulation.setEmulatedMedia', { features: [] })
    }
  })

  it('keeps a marked name, and all a current box holds, at 4.5:1 in every palette, pinned or not', () => {
    const root = document.documentElement
    const before = ['style', 'data-style', 'data-theme'].map((name) => [name, root.getAttribute(name)] as const)
    const below: string[] = []
    try {
      for (const id of PALETTE_IDS) {
        applySkin(root, DEFAULT_STYLE, id, null)
        for (const theme of ['light', 'dark']) {
          root.setAttribute('data-theme', theme)
          const page = colourOf('var(--bg)')
          const marked = [
            ...VIEWS.map((view) => [view, view.next] as const),
            ...FOCUSED.flatMap((view) => [[view, 'is-focus'] as const, [view, 'is-linked is-focus'] as const]),
          ]
          for (const [view, marks] of marked) {
            const { row, name } = rowOf(view, marks)
            // A PINNED ROW'S GROUND IS TRANSLUCENT, so what the name is read on is each ground over the one below it.
            const ground = drawnHex(page, look(row).backgroundColor, look(name).backgroundColor)
            const ratio = contrastRatio(drawnHex(look(name).color), ground)
            if (!(ratio >= 4.5)) below.push(`${id} ${theme} ${view.id} ${marks} ${ratio.toFixed(2)}`)
          }
          for (const box of BOXES) {
            for (const marks of ['is-current', 'is-linked is-current']) {
              const el = boxOf(box, marks)
              const ground = drawnHex(page, look(el).backgroundColor)
              for (const text of el.children.length > 0 ? el.children : [el]) {
                const ratio = contrastRatio(drawnHex(look(text).color), ground)
                const what = `${box.id} ${marks} “${text.textContent}”`
                if (!(ratio >= 4.5)) below.push(`${id} ${theme} ${what} ${ratio.toFixed(2)}`)
              }
            }
          }
        }
      }
    } finally {
      for (const [name, value] of before) {
        if (value === null) root.removeAttribute(name)
        else root.setAttribute(name, value)
      }
    }
    expect(below).toEqual([])
  })
})

describe('spans mark what you pinned with a box and where the machine is with an underline', () => {
  it('boxes a linked source span, without an underline', () => {
    const s = getComputedStyle(mount('<div class="cm-editor"><span class="linked">x</span></div>', '.linked'))
    expect(s.boxShadow).toContain('0px 0px 0px 1px inset')
    expect(s.textDecorationLine).toBe('none')
    expect(hasBottomEdge(s.boxShadow), s.boxShadow).toBe(false)
  })

  it('outlines the next λ redex dashed, a shape neither the contractum nor a link uses', () => {
    const next = getComputedStyle(
      mount('<div class="term"><span class="is-next-redex">x</span></div>', '.is-next-redex'),
    )
    expect(next.outlineStyle).toBe('dashed')
    expect(hasBottomEdge(next.boxShadow), next.boxShadow).toBe(false)
  })

  it('boxes a linked λ span the same way', () => {
    const s = getComputedStyle(mount('<div class="term"><span class="is-linked">x</span></div>', '.is-linked'))
    expect(s.boxShadow).toContain('0px 0px 0px 1px inset')
  })

  it('underlines the exact running focus solid, the within one dotted, and a coincidence double', () => {
    const style = (cls: string): string =>
      getComputedStyle(mount(`<div class="cm-editor"><span class="${cls}">x</span></div>`, `.${cls}`))
        .textDecorationStyle
    expect(style('is-focus-exact')).toBe('solid')
    expect(style('is-focus-within')).toBe('dotted')
    expect(style('is-focus-coincident')).toBe('double')
  })

  it('leaves the λ contractum as the one underlined mark in the λ view', () => {
    const redex = getComputedStyle(
      mount('<div class="term"><span class="is-contractum">x</span></div>', '.is-contractum'),
    )
    expect(redex.boxShadow).toContain('0px -2px 0px 0px inset')
    expect(hasBottomEdge(redex.boxShadow), redex.boxShadow).toBe(true)
    const linked = getComputedStyle(mount('<div class="term"><span class="is-linked">x</span></div>', '.is-linked'))
    expect(linked.textDecorationLine).not.toContain('underline')
    expect(hasBottomEdge(linked.boxShadow), linked.boxShadow).toBe(false)
  })
})
