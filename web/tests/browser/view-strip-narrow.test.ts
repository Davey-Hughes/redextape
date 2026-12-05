import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { stepControls } from '../../src/step-controls'
import { viewHeader, viewMenu } from '../../src/view-header'
import {
  buttonOf,
  centreOf,
  controlState,
  isShown,
  leafEl,
  linesOf,
  menuOfId,
  presetOf,
  SHELL,
  space,
  stateIdle,
  until,
} from './harness'
import { boxNameOf, headerOf, stripControlsOf, stripDrawn, stripInsideView, stripOf } from './step-boxes'

/**
 * **EXPLORER'S STEP STRIPS ON A PHONE'S SCREEN** — each view's own step controls (`view-header.ts`'s `.view-steps`, the
 * `steps` switch at `view`), in Explorer, at 320px and 390px. A strip that is one row and never wraps would squeeze
 * every strip's step text into a column a few characters wide. What is held is that each strip lies inside its view at a
 * phone's width, with its step text the width of the view's header wherever it wraps; that at a desktop's width a
 * strip is one row beside the title with the header's and `.controls`' gaps; and that at every width each control is
 * drawn and no box in the header hides text. ONE MOUNT FOR THE FILE, for the reason `app.test.ts` gives.
 */

/** Explorer's three views that step, in the order the page draws them. The source view has no strip. */
const STEPPED = ['lambda-0', 'rxm-0', 'tm-0'] as const
type Leaf = (typeof STEPPED)[number]

const headingOf = (leaf: Leaf) =>
  headerOf(leafEl(leaf)).querySelector<HTMLElement>('.view-title-heading') as HTMLElement
/**
 * A view's step text: in its strip, but the TM view's, which its status line holds (the TM width design,
 * decision 25).
 */
const stepOf = (leaf: Leaf) =>
  leafEl(leaf).querySelector<HTMLElement>(leaf === 'tm-0' ? '.tm-status .step' : '.view-steps .step') as HTMLElement
const extendOf = (leaf: Leaf) =>
  stripControlsOf(leafEl(leaf)).querySelector<HTMLButtonElement>('.extend') as HTMLButtonElement
const stepText = (leaf: Leaf) => stepOf(leaf).textContent ?? ''
const SHORT = /^step [\d,]+ of [\d,]+$/

const nameOf = (leaf: Leaf, el: HTMLElement): string =>
  `${leaf}’s ${el === stepOf(leaf) ? 'step text' : (el.getAttribute('aria-label') ?? el.textContent ?? '')}`
/** The boxes a strip draws, by name, in the order it draws them. */
const namesOf = (leaf: Leaf): string[] => stripDrawn(leafEl(leaf)).map(boxNameOf)
/** What a strip draws: the transport, the speed and the step text. The TM view's strip draws no step text. */
const boxesFor = (leaf: Leaf): string[] => [
  'back to step 0',
  'one step back',
  'one step forward',
  'to the end',
  'play',
  'playback speed',
  ...(leaf === 'tm-0' ? [] : ['the step text']),
]
/**
 * **NOTHING IN A VIEW'S HEADER HIDES TEXT EXCEPT `.step`, WHICH ELLIPSISES ON ONE LINE WITH ITS FULL TEXT IN `title`.**
 * Every other box in the header, strip, and controls must not overflow horizontally or vertically (`scrollWidth <=
 * clientWidth`, `scrollHeight <= clientHeight`); `.step` keeps one line, never overflows vertically, and carries its
 * full text in `title`. Chrome's native `<select>` reads `scrollHeight` past `clientHeight` unclipped, so it is skipped.
 */
const hidesNothing = (leaf: Leaf): void => {
  const step = stepOf(leaf)
  const holders: [string, HTMLElement][] = [
    [`${leaf}’s header`, headerOf(leafEl(leaf))],
    [`${leaf}’s strip`, stripOf(leafEl(leaf))],
    [`${leaf}’s controls box`, stripControlsOf(leafEl(leaf))],
    ...stripDrawn(leafEl(leaf))
      .filter((el) => el.tagName !== 'SELECT')
      .map((el): [string, HTMLElement] => [nameOf(leaf, el), el]),
  ]
  for (const [name, el] of holders) {
    if (el === step) {
      expect.soft(linesOf(el), `${name}’s lines`).toBe(1)
      expect.soft(el.title, `${name}’s title`).toBe(el.textContent)
    } else {
      expect.soft(el.scrollWidth, `${name}’s scroll width`).toBeLessThanOrEqual(el.clientWidth)
    }
    expect.soft(el.scrollHeight, `${name}’s scroll height`).toBeLessThanOrEqual(el.clientHeight)
  }
}
beforeAll(async () => {
  await page.viewport(1280, 800)
  document.body.innerHTML = SHELL
  await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
})

type Line = { readonly example: string; readonly name: string; holds(): void }

/**
 * **THE LINES.** `sum_to(5)` ends in every leg, so each view's line is the step count alone and none has a continue
 * button.
 */
const LINES: readonly Line[] = [
  {
    example: 'sum-to',
    name: 'sum_to(5)’s short lines',
    holds: () => {
      for (const leaf of STEPPED) {
        expect(stepText(leaf), `precondition: ${leaf}’s short line`).toMatch(SHORT)
        expect(isShown(extendOf(leaf)), `precondition: no continue button in ${leaf}`).toBe(false)
      }
    },
  },
]

/**
 * Put the page at `width` by `height` in Explorer, and **ASSERT THE STATE THE CASE MEANS TO MEASURE** before it
 * measures anything: the preset, the three views that step each drawing its strip, no view scrolled sideways, and the
 * line under test. A probe that skipped this would report whatever the previous case left behind.
 */
async function at(line: Line, width: number, height: number): Promise<void> {
  presetOf('explorer')
  await page.viewport(width, height)
  expect(innerWidth, 'precondition: the page’s width').toBe(width)
  expect(buttonOf('workspace').textContent, 'precondition: the preset').toMatch(/^explorer/i)
  expect(
    [...document.querySelectorAll<HTMLElement>('[data-leaf]')]
      .filter((pane) => pane.querySelector('.view-steps .controls') !== null)
      .map((pane) => pane.dataset.leaf),
    'precondition: the views that draw a strip',
  ).toEqual([...STEPPED])
  for (const leaf of STEPPED) {
    expect(isShown(stripControlsOf(leafEl(leaf))), `precondition: ${leaf}’s strip is drawn`).toBe(true)
    // A SIDEWAYS SCROLL WOULD BRING A CONTROL PAST THE VIEW'S EDGE BACK INTO VIEW, which is the defect this file holds.
    expect(leafEl(leaf).scrollLeft, `precondition: ${leaf} is not scrolled sideways`).toBe(0)
  }
  line.holds()
}

const PHONES = [
  [320, 568],
  [390, 844],
] as const

describe.each(LINES)('Explorer’s step strips, under $name', (line) => {
  /**
   * Pick the line's example, and wait for its line in the λ view and then for the run's result, so nothing on the
   * page moves while it is measured.
   *
   * **TWO WAITS, NOT ONE**, each within `until`'s own bound and the two together inside the hook's: the λ line is final
   * well before the other legs' result arrives.
   */
  beforeAll(async () => {
    await page.viewport(1280, 800)
    presetOf('explorer')
    const before = stepText('lambda-0')
    await userEvent.click(buttonOf('examples'))
    await userEvent.click(menuOfId('examples').querySelector(`button[data-example="${line.example}"]`) as HTMLElement)
    // THE LINE BEFORE THE PICK IS EXCLUDED BY NAME: the program it replaced also ends, in a line the short one's
    // pattern matches.
    await until(() => stepText('lambda-0') !== before && SHORT.test(stepText('lambda-0')), `${line.name} in the λ view`)
    await until(stateIdle, `${line.name}’s run to its result`)
  })

  /**
   * **NO STRIP RUNS PAST ITS VIEW, AND EVERY BOX IT DRAWS IS INSIDE THE VIEW.** The step text keeps one line (ellipsised
   * with its full text in `title` when tight), the rows of a wrapped strip are `var(--space-1)` apart, and every other
   * box hides nothing (`boxesFor`, `hidesNothing`, `stripInsideView`).
   */
  it.each(PHONES)('at %i px, every strip lies inside its view', async (width, height) => {
    try {
      await at(line, width, height)
      expect.soft(document.documentElement.scrollWidth, 'the page’s scroll width').toBeLessThanOrEqual(innerWidth)
      for (const leaf of STEPPED) {
        expect.soft(namesOf(leaf), `${leaf}’s boxes`).toEqual(boxesFor(leaf))
        hidesNothing(leaf)
        // THE TM VIEW'S STEP TEXT IS ON ITS STATUS LINE, NOT A ROW OF THE HEADER, so the header's width is not its own.
        stripInsideView(leafEl(leaf), leaf, (el) => nameOf(leaf, el), leaf === 'tm-0' ? null : stepOf(leaf))
      }
    } finally {
      for (const leaf of STEPPED) leafEl(leaf).scrollTop = 0
      scrollTo(0, 0)
    }
  })

  /**
   * **AT A DESKTOP'S WIDTH A STRIP IS ONE ROW BESIDE THE TITLE**: every box of the header (the title, each control, the
   * step text, the view's actions) on the title's vertical centre, `↺` `var(--space-2)` after the heading (the
   * header's own gap), and each box of the strip after it `var(--space-2)` after the one before (`.controls`' gap).
   * Every control is drawn and none hides text, as at a phone's width.
   *
   * **THAT IS ALL IT HOLDS, NOT WHERE EACH BOX IS.** A box that grows inside its row's room moves every box after it
   * and keeps every gap, so it leaves every case here passing. Grown past that room, the view's actions take a second
   * row, which this case catches.
   */
  it('at 1280 px, a strip is one row beside the title', async () => {
    await at(line, 1280, 800)
    for (const leaf of STEPPED) {
      expect.soft(namesOf(leaf), `${leaf}’s boxes`).toEqual(boxesFor(leaf))
      hidesNothing(leaf)
      const title = headingOf(leaf)
      const header = [
        ...headerOf(leafEl(leaf)).querySelectorAll<HTMLElement>('.view-title, button, select, .step'),
      ].filter(isShown)
      for (const el of header) {
        expect.soft(Math.abs(centreOf(el) - centreOf(title)), `${nameOf(leaf, el)} on the title’s row`).toBeLessThan(1)
      }
      const [first, ...rest] = stripDrawn(leafEl(leaf))
      expect(first?.getAttribute('aria-label'), `precondition: ${leaf}’s strip starts at ↺`).toBe('back to step 0')
      const lead = (first as HTMLElement).getBoundingClientRect().left - title.getBoundingClientRect().right
      expect.soft(Math.abs(lead - space('--space-2')), `${leaf}: the gap before ↺, ${lead}px`).toBeLessThanOrEqual(0.5)
      let before = first as HTMLElement
      for (const el of rest) {
        const gap = el.getBoundingClientRect().left - before.getBoundingClientRect().right
        expect
          .soft(Math.abs(gap - space('--space-2')), `the gap before ${nameOf(leaf, el)}, ${gap}px`)
          .toBeLessThanOrEqual(0.5)
        before = el
      }
    }
  })
})

describe('a view header’s layout stays fixed as its step text grows', () => {
  const TEXTS = ['step 0 of 1', 'step 1,000 of 1,000', 'step 1,000 of 1,000 — stopped at the step cap'] as const

  it('keeps header height, content top, and actions fixed across pane widths 200..1280 px', async () => {
    await page.viewport(1280, 800)
    await document.fonts.ready
    const pane = document.createElement('section')
    pane.className = 'pane'
    pane.style.position = 'fixed'
    pane.style.inset = '0 auto auto 0'
    const header = viewHeader(() => {})
    header.setBindings(
      [
        { kind: 'rxm', id: 'main', label: 'program' },
        { kind: 'lambda', id: 'main', label: 'program' },
      ],
      { kind: 'rxm', session: 'main' },
    )
    const menu = viewMenu(header.actions, {
      close: () => {},
      split: () => {},
      choices: () => ({ options: [], sourceAvailable: false, current: null }),
    })
    menu.setLayout(true, true)
    const controls = stepControls({
      back: () => {},
      forward: () => {},
      toNewest: () => {},
      play: () => {},
      restart: () => {},
      extend: () => {},
      speed: () => 8,
      setSpeed: () => {},
    })
    header.steps.append(controls.el)
    const body = document.createElement('div')
    body.className = 'panel'
    body.textContent = 'body'
    pane.append(header.el, body)
    document.body.append(pane)

    try {
      let sawEllipsis = false
      for (const withContinue of [false, true]) {
        for (let w = 200; w <= 1280; w += 15) {
          pane.style.width = `${w}px`
          const measure = (text: string) => {
            controls.update({
              ...controlState(true, text),
              continueLabel: withContinue ? 'continue' : null,
            })
            const hdr = header.el.getBoundingClientRect()
            const act = header.actions.getBoundingClientRect()
            const bdy = body.getBoundingClientRect()
            const step = controls.step
            return {
              headerHeight: hdr.height,
              bodyTop: bdy.top,
              actionsLeft: act.left,
              actionsTop: act.top,
              lines: linesOf(step),
              title: step.title,
              ellipsised: step.scrollWidth > step.clientWidth,
              clientWidth: step.clientWidth,
              textOverflow: getComputedStyle(step).textOverflow,
            }
          }
          const base = measure(TEXTS[0])
          for (const text of TEXTS) {
            const m = measure(text)
            const tag = `width=${w}px continue=${withContinue} text="${text}"`
            expect.soft(m.headerHeight, `${tag}: header height`).toBe(base.headerHeight)
            expect.soft(m.bodyTop, `${tag}: body top`).toBe(base.bodyTop)
            expect.soft(m.actionsLeft, `${tag}: actions left`).toBe(base.actionsLeft)
            expect.soft(m.actionsTop, `${tag}: actions top`).toBe(base.actionsTop)
            expect.soft(m.lines, `${tag}: step lines`).toBe(1)
            expect.soft(m.title, `${tag}: step title`).toBe(text)
            expect.soft(m.textOverflow, `${tag}: text-overflow`).toBe('ellipsis')
            expect.soft(m.clientWidth, `${tag}: step stays readable`).toBeGreaterThanOrEqual(40)
            if (text === TEXTS[2] && m.ellipsised) sawEllipsis = true
          }
        }
      }
      expect(sawEllipsis, 'long step text ellipsises at tight widths').toBe(true)

      // At wide widths with spare room, `continue` stays right beside `.step`, not shoved to the right edge.
      pane.style.width = '1280px'
      controls.update({ ...controlState(true, TEXTS[0]), continueLabel: 'continue' })
      const extend = controls.el.querySelector<HTMLButtonElement>('button.extend') as HTMLButtonElement
      const gap = extend.getBoundingClientRect().left - controls.step.getBoundingClientRect().right
      expect(Math.abs(gap - space('--space-2')), `gap before continue: ${gap}px`).toBeLessThanOrEqual(0.5)
      expect(controls.step.getBoundingClientRect().width, 'short step fits its text, not the whole row').toBeLessThan(
        200,
      )
    } finally {
      pane.remove()
    }
  })
})
