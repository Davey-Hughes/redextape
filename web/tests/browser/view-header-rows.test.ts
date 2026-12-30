import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { type LayoutNode, splitLeaf } from '../../src/layout'
import { STYLE_IDS } from '../../src/skin'
import { STEP_CAP as CAP, capStopLine, EXAMPLE } from './capped-steps'
import { capSessionWorkers } from './clif-fixture'
import {
  centreOf,
  chooseStyle,
  chooseTarget,
  frames,
  isShown,
  leafOf,
  moreOf,
  paneByLeaf,
  rect,
  retype,
  stateIdle,
  stepTextOf,
  until,
  viewMenu,
  watch,
} from './harness'
import { onArm64, open } from './own-flags-fixture'
import { headerOf } from './step-boxes'

/**
 * **A VIEW'S FLAGS BOX COSTS ITS HEADER NO ROW** at 1280, 1440 and 1920 px, **AND A STEP LINE AT REST NO NUMBER** at
 * 1440 and 1920. At 1280 px, and at 1440 beside `continue`, the box keeps room for a short flag, and a longer step line
 * is cut. The box, the strip and the title share one row, on which `style.css` gives each a least width and an order to
 * grow in. The figures here are those rows.
 *
 * **WHAT JUST FITS IS HELD IN INSTRUMENT ALONE**, whose fonts are the app's own. Paper and terminal draw their text in
 * the machine's, so what fits a width there is not the same on every machine: their rows are held in a window that
 * leaves the header room to spare, and beside `continue` the width the box starts at, which no font changes.
 */

const KINDS = ['rxm', 'tm', 'llvm', 'clif', 'asm'] as const
/** The kinds whose step line stands in the strip. */
const IN_STRIP = ['rxm', 'llvm', 'clif', 'asm'] as const
/** The source and the five kinds with a box, in two columns: each view half as wide as the window. */
const HALVES: LayoutNode = {
  kind: 'split',
  dir: 'row',
  sizes: [0.5, 0.5],
  children: [
    {
      kind: 'split',
      dir: 'column',
      sizes: [0.2, 0.4, 0.4],
      children: [leafOf('source', 'source'), leafOf('rxm-0', 'rxm'), leafOf('tm-0', 'tm')],
    },
    {
      kind: 'split',
      dir: 'column',
      sizes: [0.3, 0.3, 0.4],
      children: [leafOf('llvm-0', 'llvm'), leafOf('clif-0', 'clif'), leafOf('asm-0', 'asm')],
    },
  ],
}
/** The same with every view split again: each a quarter as wide as the window. */
const QUARTERS = KINDS.reduce<LayoutNode>(
  (tree, kind) => splitLeaf(tree, `${kind}-0`, 'row', `${kind}-1`, kind),
  HALVES,
)

/** Each style and the width its rows are held at: `just` where the app's own fonts draw it, and `roomy` elsewhere. */
const widths = (just: number, roomy: number) =>
  STYLE_IDS.map((style) => [style, style === 'instrument' ? just : roomy] as const)

const inHeader = (kind: string, selector: string) =>
  headerOf(paneByLeaf(`${kind}-0`)).querySelector(selector) as HTMLElement
/** How many rows the boxes of `kind`'s header stand on: a row's boxes share a centre. */
const rowsOf = (kind: string): number => {
  const centres = [...headerOf(paneByLeaf(`${kind}-0`)).querySelectorAll('.view-title, button, select, input, .step')]
    .filter((el) => el.closest('[popover]') === null && isShown(el))
    .map(centreOf)
    .sort((a, b) => a - b)
  return centres.filter((y, i) => i === 0 || y - (centres[i - 1] as number) > 2).length
}
/** The rows of each of `kinds`' headers. */
const rows = (kinds: readonly string[]) => Object.fromEntries(kinds.map((kind) => [kind, rowsOf(kind)]))
const each = <T>(kinds: readonly string[], value: T) => Object.fromEntries(kinds.map((kind) => [kind, value]))
/** Of `kinds`' step lines, those with text cut off: as drawn, or were they `line`, which no run here has. */
const cut = (kinds: readonly string[], line?: string) =>
  kinds.filter((kind) => {
    const step = inHeader(kind, '.view-steps .step')
    const drawn = step.textContent
    if (line !== undefined) step.textContent = line
    const isCut = step.scrollWidth > step.clientWidth
    step.textContent = drawn
    return isCut
  })
/** The room `kind`'s step line has, which a line too long for it fills. */
const roomOf = (kind: string): number => {
  const step = inHeader(kind, '.view-steps .step')
  const drawn = step.textContent
  step.textContent = 'step '.repeat(40)
  const { width } = rect(step)
  step.textContent = drawn
  return width
}
/** The width `kind`'s box and buttons start at, before the room over is shared out: `style.css`'s own, in any font. */
const actionsBasis = (kind: string): number => {
  const { style } = inHeader(kind, '.view-actions')
  Object.assign(style, { flexGrow: '0', flexShrink: '0' })
  const { width } = rect(inHeader(kind, '.view-actions'))
  Object.assign(style, { flexGrow: '', flexShrink: '' })
  return width
}

async function mountTree(tree: LayoutNode): Promise<EditorView> {
  await page.viewport(1280, 1200)
  const view = await open({}, { tree, focused: 'rxm-0' })
  await until(() => KINDS.every((kind) => stepTextOf(`${kind}-0`).startsWith('step 0 of ')), 'the runs')
  return view
}
/** Put the page `width` px wide in `style`. */
async function at(width: number, style: (typeof STYLE_IDS)[number]): Promise<void> {
  await page.viewport(1280, 1200)
  await chooseStyle(style)
  await page.viewport(width, 1200)
  await frames()
}
const toEnd = (kind: string) => {
  const button = inHeader(kind, '.controls .to-newest') as HTMLButtonElement
  if (!button.disabled) button.click()
}

describe('the header of a view half as wide as the window', () => {
  let view: EditorView
  const capped = capSessionWorkers()
  afterAll(() => capped.restore())
  beforeAll(async () => {
    view = await mountTree(HALVES)
  })

  it.each(STYLE_IDS)('is one row at 1280 px, in %s', async (style) => {
    await at(1280, style)
    expect(rows(KINDS)).toEqual(each(KINDS, 1))
  })

  /** Not much narrower, the box takes a row of its own. */
  it('is one row at 1108 px too', async () => {
    await at(1108, 'instrument')
    expect(rows(KINDS)).toEqual(each(KINDS, 1))
  })

  it('has all that a TM view’s strip leaves for its box', async () => {
    await at(1280, 'instrument')
    const gap = rect(inHeader('tm', '.view-steps')).right - rect(inHeader('tm', '.speed')).right
    expect(gap).toBeLessThan(1)
  })

  it('leaves the box as wide from step to step', async () => {
    await at(1280, 'instrument')
    const seen = watch(() => rect(inHeader('clif', '.flags-box')).width.toFixed(2))
    for (let i = 0; i < 12; i += 1) (inHeader('clif', 'button[aria-label="one step forward"]') as HTMLElement).click()
    await frames()
    expect(stepTextOf('clif-0'), 'precondition: a digit more').toMatch(/^step 12 of /)
    expect(seen()).toHaveLength(1)
  })

  it.each([1280, 1440, 1920])('shows the step line whole at the end of a run, at %i px', async (width) => {
    await at(width, 'instrument')
    for (const kind of IN_STRIP) toEnd(kind)
    await until(() => IN_STRIP.every((kind) => /^step (\d+) of \1$/.test(stepTextOf(`${kind}-0`))), 'the ends')
    expect(cut(IN_STRIP)).toEqual([])
    expect(cut(IN_STRIP, 'step 12,345 of 12,345')).toEqual([])
  })

  /** In px: at 1440, what 24 characters and the buttons take in the styles where both are widest; at 1920, an ending
      too. */
  it.each([
    [1440, 197],
    [1920, 300],
  ])('has room for the step line of a run past the step cap, at %i px', async (width, room) => {
    await at(width, 'instrument')
    expect(cut(IN_STRIP, 'step 100,000 of 100,000+')).toEqual([])
    for (const kind of IN_STRIP) expect(roomOf(kind), kind).toBeGreaterThan(room)
  })

  it('leaves the box room for a short flag at 1280 px', async () => {
    await at(1280, 'instrument')
    for (const kind of IN_STRIP) expect(rect(inHeader(kind, '.flags-box')).width, kind).toBeGreaterThan(45)
  })

  describe('with continue drawn', () => {
    const CAPPED = ['rxm', 'llvm'] as const
    beforeAll(async () => {
      retype(view, EXAMPLE)
      await until(() => stateIdle() && stepTextOf('rxm-0') === `step 0 of ${CAP.toLocaleString('en')}+`, 'the run')
      await until(() => stepTextOf('llvm-0') === 'step 0', 'the llvm run, whose end is past the cap')
      for (const kind of CAPPED) toEnd(kind)
      await until(() => stepTextOf('rxm-0') === capStopLine(CAP), 'the stop at the step cap')
      // THE CAP COUNTS THE LOOP'S TURNS THERE, so the step it stops at is not the cap's own number.
      await until(() => stepTextOf('llvm-0').endsWith(' — stopped at the step cap'), 'the llvm run’s own')
    })

    it.each(widths(1280, 1440))('is one row, in %s at %i px', async (style, width) => {
      await at(width, style)
      expect(isShown(inHeader('llvm', '.extend')), 'precondition').toBe(true)
      expect(rows(CAPPED)).toEqual(each(CAPPED, 1))
    })

    /** In px, as every part of the rule is: the header's inner width less 532, and no more than 104. */
    it.each([
      ['paper', 1280, 86],
      ['terminal', 1280, 86],
      ['paper', 1440, 104],
      ['terminal', 1440, 104],
    ] as const)('starts the box and its buttons, in %s at %i px, at %i px', async (style, width, basis) => {
      await at(width, style)
      expect(isShown(inHeader('llvm', '.extend')), 'precondition').toBe(true)
      expect(CAPPED.map(actionsBasis)).toEqual([basis, basis])
    })

    it.each([1280, 1440])('leaves the box room for a short flag at %i px', async (width) => {
      await at(width, 'instrument')
      for (const kind of CAPPED) expect(rect(inHeader(kind, '.flags-box')).width, kind).toBeGreaterThan(45)
    })

    it('shows the whole step line at 1920 px, and the box beside it', async () => {
      await at(1920, 'instrument')
      expect(cut(CAPPED)).toEqual([])
      expect(rect(inHeader('rxm', '.flags-box')).width).toBeGreaterThan(45)
    })
  })
})

describe('the header of a view a quarter as wide as the window', () => {
  beforeAll(async () => {
    await mountTree(QUARTERS)
  })

  it.each(widths(1920, 2240))('of a TM view is one row, in %s at %i px', async (style, width) => {
    await at(width, style)
    expect(rowsOf('tm')).toBe(1)
  })

  /** The title, the strip and the box on rows of their own, the strip on one or two. */
  it.each([
    [1280, 4, 3],
    [1440, 3, 2],
    [1920, 2, 1],
  ])('has no more rows at %i px than its strip and its box need', async (width, most, tm) => {
    await at(width, 'instrument')
    expect(rows(KINDS)).toEqual({ ...each(KINDS, most), tm })
  })

  it('of an asm view is one row at arm64, where it has no strip', async () => {
    await at(1280, 'instrument')
    await chooseTarget('arm64', { wait: false })
    await until(() => onArm64('asm-0'), 'the arm64 listing')
    await frames()
    expect(rowsOf('asm')).toBe(1)
  })
})

/** The asm view's `⋯`, the longest: in a low window it has the room under its button, and scrolls. */
describe('the ⋯ menu of an asm view in a window 500 px high', () => {
  const tree = splitLeaf(leafOf('asm-0', 'asm'), 'asm-0', 'row', 'source', 'source')
  let menu: HTMLElement
  let last: HTMLElement
  let stops: HTMLElement[]
  beforeAll(async () => {
    await page.viewport(1280, 500)
    await open({}, { tree, focused: 'asm-0' })
  })
  beforeEach(async () => {
    await page.viewport(1280, 500)
    const pane = paneByLeaf('asm-0')
    menu = viewMenu(pane)
    await userEvent.click(moreOf(pane))
    await until(() => menu.matches(':popover-open'), 'the menu to open')
    await frames()
    stops = [...menu.querySelectorAll<HTMLElement>('button:not([tabindex="-1"], [disabled])')].filter(isShown)
    last = stops.at(-1) as HTMLElement
    expect(menu.scrollHeight, 'precondition: too long for the window').toBeGreaterThan(menu.clientHeight)
    expect(rect(last).top, 'precondition: its last item is out of sight').toBeGreaterThan(innerHeight)
  })
  afterEach(() => menu.hidePopover())
  const inSight = (): void => {
    const [box, item] = [rect(menu), rect(last)]
    expect([box.top >= 0, box.bottom <= innerHeight, item.top >= box.top, item.bottom <= box.bottom]).toEqual([
      true,
      true,
      true,
      true,
    ])
  }

  it('scrolls to its last item by the wheel, which a click takes', async () => {
    await userEvent.wheel(menu, { delta: { y: 2000 } })
    await until(() => menu.scrollTop > 0 && rect(last).bottom <= innerHeight, 'the menu to scroll')
    inSight()
    const was = last.getAttribute('aria-checked')
    await userEvent.click(last)
    expect(last.getAttribute('aria-checked')).toBe(was === 'true' ? 'false' : 'true')
  })

  it('scrolls to its last item by Tab, which Space takes', async () => {
    expect(document.activeElement, 'precondition: the focus on its first item').toBe(stops[0])
    for (let i = 1; i < stops.length; i += 1) await userEvent.tab()
    expect(document.activeElement).toBe(last)
    await frames()
    inSight()
    const was = last.getAttribute('aria-checked')
    await userEvent.keyboard(' ')
    expect(last.getAttribute('aria-checked')).toBe(was === 'true' ? 'false' : 'true')
  })
})
