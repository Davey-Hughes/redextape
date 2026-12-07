import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { STEP_CAP as CAP, capStopLine, EXAMPLE } from './capped-steps'
import { capSessionWorkers, hearSessionWorkers } from './clif-fixture'
import {
  chooseEncoding,
  firstFills,
  innerOf,
  isShown,
  leafEl,
  linesOf,
  presetOf,
  pressable,
  SHELL,
  stateIdle,
  stepBar,
  until,
} from './harness'
import {
  barAt,
  barDrawn,
  barInsidePage,
  barOneRow,
  barStepOf,
  boxNameOf,
  rowGapsHold,
  rowsOf,
  stripInsideView,
  stripOf,
} from './step-boxes'

const RXM = 'rxm-0'
const PRESETS = ['debugger', 'stage'] as const
const PHONES = [
  [320, 568],
  [390, 844],
] as const
const CASES = PRESETS.flatMap((preset) => PHONES.map(([width, height]) => [preset, width, height] as const))
/** The rxm strip's transport and speed, the boxes its rows start with at a desktop's width, by name (`boxNameOf`). */
const TRANSPORT = ['back to step 0', 'one step back', 'one step forward', 'to the end', 'play', 'playback speed']
/** The long line: the rxm view's step text at its cap stop, with `continue` beside it. */
const LONG = { line: capStopLine(CAP), continue: 'continue' }

let capped: ReturnType<typeof capSessionWorkers>
let hearing: ReturnType<typeof hearSessionWorkers>

const stepButton = (name: string) =>
  leafEl(RXM).querySelector(`.view-steps .controls button[aria-label="${name}"]`) as HTMLButtonElement
const toEnd = () => leafEl(RXM).querySelector('.view-steps .controls button.to-newest') as HTMLButtonElement
const stripStep = () => stripOf(leafEl(RXM)).querySelector('.step') as HTMLElement
const stripExtend = () => stripOf(leafEl(RXM)).querySelector('.extend') as HTMLButtonElement
const barExtend = () => stepBar().querySelector('.extend') as HTMLButtonElement
/** A step text and the continue button beside it where it shows. */
const lineOf = (step: HTMLElement, extend: HTMLButtonElement) => ({
  line: step.textContent,
  continue: isShown(extend) ? extend.textContent : null,
})
/** What lies at the centre of `el`'s box: `el` where a click there reaches it. */
const hit = (el: Element): Element | null => {
  const box = el.getBoundingClientRect()
  return document.elementFromPoint((box.left + box.right) / 2, (box.top + box.bottom) / 2)
}

/**
 * The rxm view on its cap stop in Explorer, by ⏭, which seeks there once the first fill has stopped at the cap, and
 * whose press leaves the focus in the view, which makes it the one the bar drives. **AGAIN IN EACH CASE**, from a step
 * back where the view is on the stop already and ⏭ is off: a case's preset switch can move the focus out of the view.
 */
const longLine = async (): Promise<void> => {
  presetOf('explorer')
  await page.viewport(1280, 800)
  if (!pressable(toEnd())) await userEvent.click(stepButton('one step back'))
  await userEvent.click(toEnd())
  expect(lineOf(stripStep(), stripExtend()), 'precondition: the long line in the rxm strip').toEqual(LONG)
}

/**
 * **THE LONG LINE AT A PHONE'S WIDTH, ON A WORKER WHOSE TM AND RXM RUNS STOP AT `STEP_CAP` STEPS**: the rxm view at its
 * cap stop, its step text with the stop's tail and `continue` beside it, on the one step bar of Debugger and Stage and
 * in Explorer's rxm strip. What `step-bar-narrow.test.ts` and `view-strip-narrow.test.ts` hold of a short line, through
 * `step-boxes.ts`, with what the long one adds: `continue` clickable where it lies, and a step text that wraps. One
 * compile for the file, whose cases only look. **IN THE STRIP'S CASES EVERY GEOMETRY ASSERTION IS SOFT, EVERY
 * PRECONDITION HARD**, so a red run names each property that fails.
 */
describe('the long line at the rxm cap stop, at a phone’s width, on the capped worker', () => {
  beforeAll(async () => {
    capped = capSessionWorkers()
    hearing = hearSessionWorkers()
    await page.viewport(1280, 800)
    document.body.innerHTML = SHELL
    const view: EditorView = await (await import('../../src/main')).ready
    // THE FIRST LOAD'S EXAMPLE IS UNARY, WHICH EXAMPLE'S TM LEG DECLINES.
    await chooseEncoding('binary')
    await until(stateIdle, 'the first load’s example run under binary')
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: EXAMPLE } })
    await firstFills(hearing.heard, RXM)
  })
  afterAll(() => {
    hearing.restore()
    capped.restore()
  })

  /** The long line on the bar in `preset` at `width` by `height`, the bar driving the rxm view. */
  const barLongAt = async (preset: (typeof PRESETS)[number], width: number, height: number): Promise<void> => {
    await longLine()
    await barAt(preset, width, height, 'rxm', () =>
      expect(lineOf(barStepOf(stepBar()), barExtend()), 'precondition: the long line on the bar').toEqual(LONG),
    )
  }

  /** The long line in Explorer's rxm strip at `width` by `height`, the view not scrolled sideways. */
  const stripAt = async (width: number, height: number): Promise<void> => {
    await longLine()
    await page.viewport(width, height)
    expect(innerWidth, 'precondition: the page’s width').toBe(width)
    expect(isShown(stripOf(leafEl(RXM))), 'precondition: the rxm strip is drawn').toBe(true)
    expect(leafEl(RXM).scrollLeft, 'precondition: the rxm view is not scrolled sideways').toBe(0)
    expect(lineOf(stripStep(), stripExtend()), 'precondition: the long line in the rxm strip').toEqual(LONG)
  }

  /**
   * At a phone's width the bar lies inside the page (`barInsidePage`), `continue` is clickable at its centre, and the
   * long step text stays on one ellipsised line with its full text in `title`.
   */
  it.each(CASES)(
    'on the step bar in %s at %i px, lies inside the page with continue clickable',
    async (preset, width, height) => {
      try {
        await barLongAt(preset, width, height)
        barInsidePage(stepBar())
        expect(hit(barExtend()), 'what lies at continue’s centre').toBe(barExtend())
        const step = barStepOf(stepBar())
        expect(linesOf(step), 'the long step text’s lines').toBe(1)
        expect(step.scrollWidth, 'the long step text ellipsises when tight').toBeGreaterThan(step.clientWidth)
        expect(step.title, 'the long step text’s title').toBe(LONG.line)
      } finally {
        scrollTo(0, 0)
      }
    },
  )

  /** At a desktop's width the bar is one row, its boxes one gap apart (`barOneRow`), with `continue` the last box. */
  it.each(PRESETS)('on the step bar in %s at 1280 px, is one row, its boxes one gap apart', async (preset) => {
    try {
      await barLongAt(preset, 1280, 800)
      barOneRow(stepBar())
      expect(barDrawn(stepBar()).at(-1), 'continue last').toBe(barExtend())
    } finally {
      scrollTo(0, 0)
    }
  })

  /**
   * At a phone's width the rxm strip and every box it draws lie inside the view; the long step text stays on one
   * ellipsised line with its full text in `title`; `continue` is one line at 390 px and two at most at 320 px; the rows
   * are `var(--space-1)` apart; and `continue` is hit-testable once scrolled vertically into view.
   */
  it.each(PHONES)(
    'in Explorer’s rxm strip at %i px, lies inside the view with continue clickable without a sideways scroll',
    async (width, height) => {
      try {
        await stripAt(width, height)
        // READ AFTER `stripAt`, whose preset switch can build the view again.
        const view = leafEl(RXM)
        expect.soft(document.documentElement.scrollWidth, 'the page’s scroll width').toBeLessThanOrEqual(innerWidth)
        stripInsideView(view, 'the rxm view', boxNameOf, stripStep())
        const step = stripStep()
        expect.soft(linesOf(step), 'the long step text’s lines').toBe(1)
        expect.soft(step.scrollWidth, 'the long step text ellipsises when tight').toBeGreaterThan(step.clientWidth)
        expect.soft(step.title, 'the long step text’s title').toBe(LONG.line)
        expect.soft(linesOf(stripExtend()), 'continue’s lines').toBeOneOf(width === 320 ? [1, 2] : [1])
        const b = stripExtend()
        const below = b.getBoundingClientRect().bottom - (view.getBoundingClientRect().top + view.clientTop)
        if (below > view.clientHeight) view.scrollTop += below - view.clientHeight
        if (b.getBoundingClientRect().bottom > innerHeight)
          scrollTo(0, scrollY + b.getBoundingClientRect().bottom - innerHeight)
        expect(view.scrollLeft, 'precondition: the view is not scrolled sideways').toBe(0)
        expect(scrollX, 'precondition: the page is not scrolled sideways').toBe(0)
        expect.soft(hit(b), 'what lies at continue’s centre').toBe(b)
      } finally {
        leafEl(RXM).scrollTop = 0
        scrollTo(0, 0)
      }
    },
  )

  /**
   * At a desktop's width the rxm strip is the transport, the speed, the ellipsised step text and `continue`, each box one
   * line: one row at 1280 px, and two at 960 px, where the view has no room for `continue` beside the step text.
   */
  it.each([
    [1280, 'one row, continue last', [[...TRANSPORT, 'the step text', 'continue']]],
    [960, 'two rows, continue on the second', [[...TRANSPORT, 'the step text'], ['continue']]],
  ] as const)('in Explorer’s rxm strip at %i px, is %s, each box one line', async (width, _, rows) => {
    await stripAt(width, 800)
    const view = leafEl(RXM)
    const step = stripStep()
    expect
      .soft(
        rowsOf(view).map((r) => r.boxes.map(boxNameOf)),
        'the rxm strip’s rows',
      )
      .toEqual(rows)
    expect.soft(linesOf(step), 'the long step text’s lines').toBe(1)
    expect.soft(step.scrollWidth, 'the long step text ellipsises when tight').toBeGreaterThan(step.clientWidth)
    expect.soft(step.title, 'the long step text’s title').toBe(LONG.line)
    expect.soft(linesOf(stripExtend()), 'continue’s lines').toBe(1)
    expect.soft(hit(stripExtend()), 'what lies at continue’s centre').toBe(stripExtend())
    rowGapsHold(view, 'the rxm view')
    expect
      .soft(stripOf(view).getBoundingClientRect().right, 'the strip’s right')
      .toBeLessThanOrEqual(innerOf(view).right)
  })
})
