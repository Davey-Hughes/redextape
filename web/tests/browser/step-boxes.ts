import { expect } from 'vitest'
import { page } from 'vitest/browser'
import { buttonOf, centreOf, innerOf, isShown, linesOf, presetOf, space, stepBar } from './harness'

/**
 * **THE BOXES THE STEP BAR AND A VIEW'S STEP STRIP DRAW, AND WHAT THE NARROW-WIDTH FILES HOLD OF THEM**, in one place
 * for every line those files put there: a layout or a browser's rounding met under one line is then met under all.
 */

export const barTitleOf = (bar: HTMLElement) => bar.querySelector<HTMLElement>('.step-bar-title') as HTMLElement
export const barStepOf = (bar: HTMLElement) => bar.querySelector<HTMLElement>('.step') as HTMLElement
const barRestartOf = (bar: HTMLElement) =>
  bar.querySelector<HTMLButtonElement>('button[aria-label="back to step 0"]') as HTMLButtonElement

/** Every box `bar` draws, in the order it draws them: the title, each control, and the step text. */
export const barDrawn = (bar: HTMLElement): HTMLElement[] =>
  [...bar.querySelectorAll<HTMLElement>('.step-bar-title, button, select, .step')].filter(isShown)
const barNameOf = (bar: HTMLElement, el: HTMLElement): string =>
  el === barTitleOf(bar)
    ? 'the title'
    : el === barStepOf(bar)
      ? 'the step text'
      : (el.getAttribute('aria-label') ?? el.textContent ?? '')

/**
 * Put the page at `width` by `height` on `preset`, with the step bar in view, and **ASSERT THE STATE THE CASE MEANS TO
 * MEASURE** before it measures anything: the preset, the bar on the page and driving the view titled `drives`, and
 * `holds`, the line under test. A probe that skipped this would report whatever the previous case left behind.
 */
export async function barAt(
  preset: 'debugger' | 'stage',
  width: number,
  height: number,
  drives: string,
  holds: () => void,
): Promise<void> {
  presetOf(preset)
  await page.viewport(width, height)
  expect(innerWidth, 'precondition: the page’s width').toBe(width)
  expect(buttonOf('workspace').textContent, 'precondition: the preset').toMatch(new RegExp(`^${preset}`, 'i'))
  expect(stepBar().hidden, 'precondition: the bar is on the page').toBe(false)
  expect(barTitleOf(stepBar()).textContent, `precondition: the bar drives ${drives}`).toBe(drives)
  holds()
  // VERTICALLY ONLY: a sideways scroll would bring a control past the page's edge back into view, which is the
  // defect these files hold, and `elementFromPoint` sees only what is in the viewport.
  scrollTo(0, scrollY + stepBar().getBoundingClientRect().top)
  expect(scrollX, 'precondition: the page is not scrolled sideways').toBe(0)
  const box = stepBar().getBoundingClientRect()
  expect(box.top, 'precondition: the bar’s top is in view').toBeGreaterThanOrEqual(0)
  // UNDER A PIXEL OF ROOM: Firefox scrolls by whole pixels, so a bar ending a fractional pixel down the page's last
  // screen can stand that fraction past the viewport's bottom with the page scrolled as far as it goes.
  expect(box.bottom, 'precondition: the bar’s bottom is in view').toBeLessThan(innerHeight + 1)
}

/**
 * **THE PAGE DOES NOT SCROLL SIDEWAYS, AND EVERY BOX `bar` DRAWS IS ON IT.** The page's width first, since that is what
 * a phone shows; then each box, since a box can run past the edge of a bar that clips or scrolls rather than widening
 * the page.
 *
 * **A STEP TEXT SET ON MORE THAN ONE LINE IS AS WIDE AS THE BAR**, so a bar that keeps the page's width by squeezing the
 * step text into a column a few characters wide fails here. The step text may wrap, but only on a row of its own, where
 * it has the bar's whole width.
 *
 * **THE TITLE SHARES ITS ROW WITH `↺`**: the title and every control flow as one wrapping line, so the title costs the bar
 * no row of its own.
 */
export function barInsidePage(bar: HTMLElement): void {
  expect(document.documentElement.scrollWidth, 'the page’s scroll width').toBeLessThanOrEqual(innerWidth)
  for (const el of barDrawn(bar)) {
    const box = el.getBoundingClientRect()
    expect(box.left, `${barNameOf(bar, el)}’s left`).toBeGreaterThanOrEqual(0)
    expect(box.right, `${barNameOf(bar, el)}’s right`).toBeLessThanOrEqual(innerWidth)
  }
  const padding = getComputedStyle(bar)
  const room =
    bar.getBoundingClientRect().width - Number.parseFloat(padding.paddingLeft) - Number.parseFloat(padding.paddingRight)
  if (linesOf(barStepOf(bar)) > 1) {
    expect(barStepOf(bar).getBoundingClientRect().width, 'a wrapped step text’s width').toBeGreaterThanOrEqual(
      room - 0.5,
    )
  }
  expect(Math.abs(centreOf(barRestartOf(bar)) - centreOf(barTitleOf(bar))), '↺ on the title’s row').toBeLessThan(1)
}

/**
 * **AT A DESKTOP'S WIDTH THE BAR IS ONE ROW, ITS BOXES ONE GAP APART**: every box on the title's vertical centre, the
 * title at the bar's content edge, and each box after it, `↺` first, `var(--space-2)` after the one before, the gap a
 * view header keeps between its heading and its `↺`.
 *
 * **THAT IS ALL IT HOLDS, NOT WHERE EACH BOX IS.** A change to a box's own width, or to the bar's padding, can leave
 * every check here passing.
 */
export function barOneRow(bar: HTMLElement): void {
  const boxes = barDrawn(bar)
  expect(boxes[0], 'the title first').toBe(barTitleOf(bar))
  expect(boxes[1], 'then ↺').toBe(barRestartOf(bar))
  for (const el of boxes) {
    expect(Math.abs(centreOf(el) - centreOf(barTitleOf(bar))), `${barNameOf(bar, el)} on the title’s row`).toBeLessThan(
      1,
    )
  }
  const start = bar.getBoundingClientRect().left + Number.parseFloat(getComputedStyle(bar).paddingLeft)
  expect(barTitleOf(bar).getBoundingClientRect().left, 'the title at the bar’s start').toBeCloseTo(start, 1)
  const want = space('--space-2')
  for (let i = 1; i < boxes.length; i += 1) {
    const el = boxes[i] as HTMLElement
    const gap = el.getBoundingClientRect().left - (boxes[i - 1] as HTMLElement).getBoundingClientRect().right
    expect(Math.abs(gap - want), `the gap before ${barNameOf(bar, el)}: ${gap}px, not ${want}px`).toBeLessThanOrEqual(
      0.5,
    )
  }
}

export const headerOf = (view: HTMLElement) => view.querySelector<HTMLElement>('.view-header') as HTMLElement
export const stripOf = (view: HTMLElement) => view.querySelector<HTMLElement>('.view-steps') as HTMLElement
export const stripControlsOf = (view: HTMLElement) =>
  stripOf(view).querySelector<HTMLElement>('.controls') as HTMLElement

/** Every box `view`'s strip draws, in the order it draws them: each control, the step text, and a continue button. */
export const stripDrawn = (view: HTMLElement): HTMLElement[] =>
  [...stripControlsOf(view).querySelectorAll<HTMLElement>('button, select, .step')].filter(isShown)

/** A box of a strip by what it reads as: its label, or `the step text`. */
export const boxNameOf = (el: HTMLElement): string =>
  el.matches('.step') ? 'the step text' : (el.getAttribute('aria-label') ?? el.textContent ?? '')

/**
 * The width `view`'s header gives a row of its own: its content box. **MEASURED FROM THE HEADER, NOT FROM THE STRIP**:
 * a strip that gave up some of that row (a margin, a narrower box) would measure its own step text against its own
 * narrower width and pass.
 */
export const roomOf = (view: HTMLElement): number => {
  const style = getComputedStyle(headerOf(view))
  return headerOf(view).clientWidth - Number.parseFloat(style.paddingLeft) - Number.parseFloat(style.paddingRight)
}

export type Row = { centre: number; top: number; bottom: number; readonly boxes: HTMLElement[] }

/**
 * The rows `view`'s strip sets its boxes on, top to bottom, each from its first box's top to its last box's bottom, with
 * its boxes in the order it draws them. The strip centres every box on its row, so the boxes of one row share a centre,
 * and the row's tallest box spans it.
 */
export const rowsOf = (view: HTMLElement): Row[] => {
  const rows: Row[] = []
  for (const el of stripDrawn(view)) {
    const box = el.getBoundingClientRect()
    const row = rows.find((r) => Math.abs(r.centre - centreOf(el)) < 1)
    if (row === undefined) rows.push({ centre: centreOf(el), top: box.top, bottom: box.bottom, boxes: [el] })
    else {
      row.top = Math.min(row.top, box.top)
      row.bottom = Math.max(row.bottom, box.bottom)
      row.boxes.push(el)
    }
  }
  return rows.sort((a, b) => a.top - b.top)
}

/** Each gap between one row of `view`'s strip and the next, in pixels. */
export const rowGapsOf = (view: HTMLElement): number[] =>
  rowsOf(view).flatMap((row, i, rows) => (i === 0 ? [] : [row.top - (rows[i - 1] as Row).bottom]))

/** Each gap between one row of `view`'s strip and the next is `var(--space-1)`, the step bar's own row gap. */
export function rowGapsHold(view: HTMLElement, label: string): void {
  for (const gap of rowGapsOf(view))
    expect.soft(Math.abs(gap - space('--space-1')), `${label}: a gap between rows, ${gap}px`).toBeLessThanOrEqual(0.5)
}

/**
 * At a phone's width: `view`'s strip and every box it draws lie inside the view's padding box (`innerOf`), since a view
 * scrolls rather than widening the page; `step`, where it is set on more than one line, is as wide as the header's
 * room (`roomOf`); and the rows are one gap apart (`rowGapsHold`). Soft, each named from `label` or by `nameOf`.
 */
export function stripInsideView(
  view: HTMLElement,
  label: string,
  nameOf: (el: HTMLElement) => string,
  step: HTMLElement | null,
): void {
  const inner = innerOf(view)
  for (const [name, el] of [
    [`${label}’s strip`, stripOf(view)] as const,
    ...stripDrawn(view).map((el) => [nameOf(el), el] as const),
  ]) {
    const box = el.getBoundingClientRect()
    expect.soft(box.left, `${name}’s left`).toBeGreaterThanOrEqual(inner.left)
    expect.soft(box.right, `${name}’s right`).toBeLessThanOrEqual(inner.right)
  }
  if (step !== null && linesOf(step) > 1)
    expect
      .soft(step.getBoundingClientRect().width, `${label}’s wrapped step text’s width`)
      .toBeGreaterThanOrEqual(roomOf(view) - 0.5)
  rowGapsHold(view, label)
}
