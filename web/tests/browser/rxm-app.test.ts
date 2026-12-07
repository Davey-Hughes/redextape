import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { bindingKey } from '../../src/view-header'
import { compile, paneByLeaf, pickPreset, SHELL, segments, stageTab, until, viewMenu } from './harness'
import { pressToEnd } from './user-event-fixture'

/**
 * The rxm leg through the whole app (Plan 7 part 5 spec §5–§6): a compile reaches the rxm view of a four-view page,
 * the step controls drive it, the readout carries its segment, and a program one backend declines is still run by the
 * others. `rxm-pane.test.ts` holds the view on its own; this holds the wiring that feeds it.
 */

const SAMPLE = 'let x = 40; x + 2'
/** 34 ones multiplied: one multiplication past `MAX_MUL_INSTRS`, so the TM refuses the machine; rxm runs 68 instructions. */
const TOO_LARGE_FOR_TM = Array.from({ length: 34 }, () => '1').join(' * ')
/** A function passed where the first-order backends cannot follow it: λ runs it, rxm and TM decline. */
const HIGHER_ORDER = 'fn inc(x) { x + 1 } fn t(g) { g(3) } fn ap(h, y) { h(y) } t(inc) + ap(t, inc)'
const FACT3 = 'fn fact(n) { if n == 0 { 1 } else { n * fact(n - 1) } } fact(3)'
/**
 * `upto(600)`: 8,413 instructions, whose frames carry up to eight saved frames and sixteen cells, so recording them
 * passes `HISTORY_BYTES` before the run's end. The TM declines it (a value too wide for the encoding) and the λ leg's
 * first fill ends first, so the rxm leg is the one this waits on.
 */
const UPTO = 'fn upto(n) { if n == 0 { nil } else { cons(n, upto(n - 1)) } } upto(600)'
/**
 * 437 instructions, then pc52's `tail r1, r2` in `bad`, which faults on an empty list after pc51 writes `r2`: the
 * fault is step 438, a step of its own.
 */
const FAULTING = [
  'fn upto(n) { if n == 0 { nil } else { cons(n, upto(n - 1)) } }',
  'fn len(xs) { if is_empty(xs) { 0 } else { 1 + len(tail(xs)) } }',
  'fn sum(xs) { if is_empty(xs) { 0 } else { head(xs) + sum(tail(xs)) } }',
  'fn bad(xs) { head(tail(tail(xs))) }',
  'let a = upto(10); sum(a) + len(a) + bad(cons(1, nil))',
].join('\n')

let view: EditorView

const rows = (leaf = 'rxm-0') => [...paneByLeaf(leaf).querySelectorAll<HTMLElement>('.rxm-row')]
const rowText = (r: HTMLElement) => r.querySelector('.rxm-cell')?.textContent ?? ''
const listing = (leaf = 'rxm-0') => paneByLeaf(leaf).querySelector<HTMLElement>('.rxm-listing') as HTMLElement
const stepOf = (leaf: string) => paneByLeaf(leaf).querySelector('.step')?.textContent ?? ''
const control = (label: string, leaf = 'rxm-0') =>
  [...paneByLeaf(leaf).querySelectorAll<HTMLButtonElement>('.controls button')].find((b) => b.textContent === label)
const register = (name: string) =>
  [...paneByLeaf('rxm-0').querySelectorAll<HTMLElement>('.rxm-register')].find(
    (r) => r.querySelector('dt')?.textContent === name,
  )

/**
 * Open `leaf`'s ⋯ menu with the pointer and hold that every item it holds is drawn, that every group holds an item
 * after its label, and that no other part of the list is left with no item after it. Answers each item's class.
 */
async function menuDrawn(leaf: string): Promise<string[]> {
  const pane = paneByLeaf(leaf)
  const more = pane.querySelector<HTMLButtonElement>('button.view-more')
  expect(more, `${leaf}: a ⋯ button`).not.toBeNull()
  await userEvent.click(more as HTMLButtonElement)
  await until(() => viewMenu(pane).matches(':popover-open'), 'the view menu to open')
  const menu = viewMenu(pane)
  const items = [...menu.querySelectorAll<HTMLButtonElement>('.view-menu-main button')]
  expect(items.length, 'precondition: the menu holds items').toBeGreaterThan(0)
  for (const item of items) {
    const box = item.getBoundingClientRect()
    expect([box.width > 0, box.height > 0], `${item.className}: a drawn box`).toEqual([true, true])
  }
  const parts = [...(menu.querySelector('.view-menu-main') as HTMLElement).children]
  const holdsItem = (part: Element) => part.matches('button') || part.querySelector('button') !== null
  for (const [i, part] of parts.entries()) {
    if (part.classList.contains('view-menu-group'))
      expect(
        part.querySelector('.view-menu-group-label ~ button'),
        `${part.className}: a group with no item`,
      ).not.toBeNull()
    else if (!holdsItem(part))
      expect(parts.slice(i + 1).some(holdsItem), `${part.className}: a part with no item after it`).toBe(true)
  }
  await userEvent.keyboard('{Escape}')
  return items.map((item) => item.className)
}

/** Pick `key` (`bindingKey(kind, session)`) through `leaf`'s title menu, as `harness.ts`'s `pickBinding` does. */
function pick(leaf: string, key: string): void {
  const title = paneByLeaf(leaf).querySelector<HTMLButtonElement>('button.view-title')
  if (title === null) throw new Error(`no title-selector on [data-leaf="${leaf}"]`)
  title.click()
  const menu = document.getElementById(title.getAttribute('aria-controls') ?? '')
  const item = menu?.querySelector<HTMLButtonElement>(`button[data-binding="${key}"]`)
  if (item == null) throw new Error(`[data-leaf="${leaf}"] offers no ${key}`)
  item.click()
}

beforeAll(async () => {
  await page.viewport(1280, 1600)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await compile(view, SAMPLE)
})

describe('the rxm leg in the app', () => {
  it('is a view of its own, showing the program’s listing', async () => {
    await until(() => rows().length > 0, 'the rxm listing to draw')
    expect(paneByLeaf('rxm-0').dataset.kind).toBe('rxm')
    expect(paneByLeaf('rxm-0').querySelector('.view-title')?.textContent).toBe('rxm · program')
    expect(rows().map(rowText)).toEqual([
      'pc0li r0, #40',
      'pc1mov r1, r0',
      'pc2li r2, #2',
      'pc3add rr, r1, r2',
      'pc4halt',
    ])
  })

  it('records every instruction, and the readout counts them in its own segment', () => {
    // ALL FIVE RECORDED, AND THE RUN OPENS ON STEP 0, ready to step from its start.
    expect(stepOf('rxm-0')).toBe('step 0 of 5')
    expect(segments()).toContain('rxm 42 · 5 instructions')
    expect(segments().map((s) => s.split(' ')[0])).toEqual(['λ', 'rxm', 'TM'])
  })

  it('draws every item of its ⋯ menu, with no group or other part left empty', () => menuDrawn('rxm-0'))

  it('draws every item of the TM view’s ⋯ menu too, with no group or other part left empty', () => menuDrawn('tm-0'))

  it('draws every item of the λ view’s ⋯ menu too, with no group or other part left empty', () => menuDrawn('lambda-0'))

  // THE SOURCE VIEW HOLDS THE PAGE'S ONE EDITOR, so its menu is the one with a document to format.
  it('offers format in the source view’s ⋯ menu and in no other view’s', async () => {
    for (const leaf of ['lambda-0', 'tm-0', 'rxm-0']) {
      const items = await menuDrawn(leaf)
      expect(items, `${leaf}: a format item`).not.toContain('format-doc')
    }
    expect(await menuDrawn('source'), 'the source view: a format item').toContain('format-doc')
  })

  it('steps from the start, the listing marking what runs next and the registers what changed', async () => {
    control('↺')?.click()
    await until(() => stepOf('rxm-0').startsWith('step 0 of'), 'the rxm view to restart')
    expect(listing().querySelector('.rxm-row.is-next')?.textContent).toContain('pc0')
    control('▶')?.click()
    await until(() => stepOf('rxm-0').startsWith('step 1 of'), 'one step')
    expect(listing().querySelector('.rxm-row.is-next')?.textContent).toContain('pc1')
    const r0 = register('r0')
    expect(r0?.querySelector('dd')?.textContent).toBe('40')
    expect(r0?.classList.contains('is-changed')).toBe(true)
  })

  it('runs a program the TM refuses to build, and says why the TM declined', async () => {
    await compile(view, TOO_LARGE_FOR_TM)
    await until(() => stepOf('rxm-0') === 'step 0 of 68', 'the rxm leg to record its 68 instructions')
    expect(stepOf('tm-0')).toBe('the machine this program needs is too large to build')
    expect(segments()).toContain('rxm 1 · 68 instructions')
  })

  it('declines a program rxm cannot lower, with the reason, while λ runs it', async () => {
    await compile(view, HIGHER_ORDER)
    await until(() => stepOf('rxm-0').startsWith('the rxm backend does not support'), 'the rxm leg to decline')
    expect(rows()).toHaveLength(0)
    const rxm = segments().find((s) => s.startsWith('rxm '))
    expect(rxm).toMatch(/^rxm declined — the rxm backend does not support /)
    expect(segments().find((s) => s.startsWith('λ '))).toMatch(/^λ 8 · /)
  })
})

describe('an rxm view made after the compile', () => {
  it('is told the listing the session kept, when a view is picked onto rxm from its title', async () => {
    await compile(view, SAMPLE)
    pick('lambda-0', bindingKey('rxm', 'source'))
    await until(() => paneByLeaf('lambda-0').dataset.kind === 'rxm', 'the λ view to become an rxm view')
    await until(() => rows('lambda-0').length > 0, 'the new rxm view to draw')
    expect(rows('lambda-0').map(rowText)).toEqual(rows('rxm-0').map(rowText))
    pick('lambda-0', bindingKey('lambda', 'source'))
    await until(() => paneByLeaf('lambda-0').dataset.kind === 'lambda', 'the view to go back to λ')
  })

  it('is told the listing it missed while off the page, when the stage shows it', async () => {
    pickPreset('stage')
    stageTab('lambda-0')?.click()
    await until(() => document.querySelector('.pane[data-leaf="rxm-0"]') === null, 'the rxm view to leave the page')
    await compile(view, FACT3)
    stageTab('rxm-0')?.click()
    // fact(3): 21 instructions under 4 labels.
    await until(() => listing().getAttribute('aria-rowcount') === '25', 'the rxm view to show the new listing')
    pickPreset('explorer')
  })
})

describe('an rxm run past its first fill', () => {
  /** The step the view stands on, the count after "step". */
  const step = (text: string): number => Number((text.match(/^step ([\d,]+)/)?.[1] ?? '').replaceAll(',', ''))

  /**
   * **THE RXM LEG'S `⏭` PAST ITS FIRST FILL.** A first fill short of the end costs history, not the answer — `compile`
   * already ran the program to its end — so `⏭` runs the leg on to that end, the view following (`streams.ts`'s `run`).
   */
  it('records on to the end by ⏭, the view following past where the first fill stopped', async () => {
    await compile(view, UPTO)
    const stopped = await pressToEnd(paneByLeaf('rxm-0'))
    expect(stopped, 'the first fill stopped short of its 8,413 instructions').toBeLessThan(8_413)
    const toEnd = paneByLeaf('rxm-0').querySelector('.controls button.to-newest') as HTMLButtonElement
    await until(() => step(stepOf('rxm-0')) > stopped, 'the view to follow the rxm run past where it stopped')
    await until(
      () => toEnd.getAttribute('aria-label') === 'to the end' && !stepOf('rxm-0').includes('…'),
      'the rxm run to end',
    )
  })
})

/**
 * **A RUN THAT FAULTS ENDS WITH NOTHING MARKED TO RUN NEXT, ON THE FAULT'S OWN STEP.** The faulting instruction never
 * completes, so the fault is a step of its own on the same row: that row in view and unmarked, as a halt's is, and no
 * register marked written. The step before it marks the faulting row next and keeps pc51's write of `r2`.
 */
describe('an rxm run that faults', () => {
  const inView = (pc: number): boolean => {
    const row = rows().find((r) => rowText(r).startsWith(`pc${pc}`))
    if (row === undefined) return false
    const r = row.getBoundingClientRect()
    const box = listing().getBoundingClientRect()
    return r.top >= box.top - 0.5 && r.bottom <= box.bottom + 0.5
  }

  const changed = () =>
    [...paneByLeaf('rxm-0').querySelectorAll('.rxm-register.is-changed')].map((r) => r.querySelector('dt')?.textContent)

  it('marks no row at its end, with the faulting row in view, and ◀ marks that row with its write kept', async () => {
    await compile(view, FAULTING)
    await until(() => stepOf('rxm-0').startsWith('step 0 of 438'), 'the rxm leg to record its 438 steps')
    await pressToEnd(paneByLeaf('rxm-0'))
    await until(() => stepOf('rxm-0').startsWith('step 438 of 438'), 'the rxm view to reach its end')
    expect(listing().querySelector('.rxm-row.is-next')).toBeNull()
    expect(inView(52), 'the faulting row in view').toBe(true)
    expect(changed(), 'the fault wrote nothing').toEqual([])
    control('◀')?.click()
    await until(() => stepOf('rxm-0').startsWith('step 437 of 438'), 'one step back')
    expect(listing().querySelector('.rxm-row.is-next')?.textContent).toContain('pc52')
    expect(changed(), "pc51's write").toEqual(['r2'])
  })
})
