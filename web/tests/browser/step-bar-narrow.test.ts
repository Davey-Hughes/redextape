import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { createStepBar } from '../../src/step-bar'
import {
  buttonOf,
  controlState,
  isShown,
  linesOf,
  menuOfId,
  presetOf,
  SHELL,
  space,
  stateIdle,
  stepBar,
  until,
} from './harness'
import { barAt, barInsidePage, barOneRow, barStepOf } from './step-boxes'

/**
 * **THE ONE STEP BAR ON A PHONE'S SCREEN** — the `steps` switch at `bar` (`step-bar.ts`), in the two presets that put
 * it there, at 320px and 390px. A bar that is one row and never wraps would widen the page at 320px, and, where the page
 * holds, squeeze the step text into a column a few characters wide. What is held is that each of its boxes lies inside
 * the page at a phone's width, and that at a desktop's width the bar is one row, its boxes one gap apart.
 * ONE MOUNT FOR THE FILE, for the reason `app.test.ts` gives.
 */

type Preset = 'debugger' | 'stage'

const extend = () => stepBar().querySelector<HTMLButtonElement>('.extend') as HTMLButtonElement
const stepText = () => barStepOf(stepBar()).textContent ?? ''

beforeAll(async () => {
  await page.viewport(1280, 800)
  document.body.innerHTML = SHELL
  await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
})

type Line = { readonly example: string; readonly name: string; holds(): void }

/** **THE LINE THE BAR CARRIES.** `sum_to(5)` ends, so its line is the step count alone and no continue button shows. */
const LINES: readonly Line[] = [
  {
    example: 'sum-to',
    name: 'sum_to(5)’s short line',
    holds: () => {
      expect(stepText(), 'precondition: the short line').toMatch(/^step [\d,]+ of [\d,]+$/)
      expect(isShown(extend()), 'precondition: no continue button').toBe(false)
    },
  },
]

const PRESETS: readonly Preset[] = ['debugger', 'stage']
const PHONES = [
  [320, 568],
  [390, 844],
] as const
const CASES = PRESETS.flatMap((preset) => PHONES.map(([width, height]) => [preset, width, height] as const))

describe.each(LINES)('the step bar, under $name', (line) => {
  /**
   * Pick the line's example, and wait for its line on the bar and then for the run's result, so nothing on the page
   * moves while it is measured.
   *
   * **TWO WAITS, NOT ONE**, each within `until`'s own bound and the two together inside the hook's: the λ line is final
   * well before the other legs' result arrives.
   */
  beforeAll(async () => {
    await page.viewport(1280, 800)
    presetOf('debugger')
    const before = stepText()
    await userEvent.click(buttonOf('examples'))
    await userEvent.click(menuOfId('examples').querySelector(`button[data-example="${line.example}"]`) as HTMLElement)
    // THE LINE BEFORE THE PICK IS EXCLUDED BY NAME: the program it replaced also ends, in a line the short one's
    // pattern matches.
    await until(() => stepText() !== before && /^step [\d,]+ of [\d,]+$/.test(stepText()), `${line.name} on the bar`)
    await until(stateIdle, `${line.name}’s run to its result`)
  })

  /** At a phone's width the bar lies inside the page (`barInsidePage`), the bar driving the λ view. */
  it.each(CASES)('in %s at %i px, lies inside the page', async (preset, width, height) => {
    try {
      await barAt(preset, width, height, 'λ · program', line.holds)
      barInsidePage(stepBar())
    } finally {
      scrollTo(0, 0)
    }
  })

  /** At a desktop's width the bar is one row, its boxes one gap apart (`barOneRow`). */
  it.each(PRESETS)('in %s at 1280 px, is one row, its boxes one gap apart', async (preset) => {
    try {
      await barAt(preset, 1280, 800, 'λ · program', line.holds)
      barOneRow(stepBar())
    } finally {
      scrollTo(0, 0)
    }
  })
})

describe('the step bar’s layout stays fixed as its step text grows', () => {
  const TEXTS = ['step 0 of 1', 'step 1,000 of 1,000', 'step 1,000 of 1,000 — stopped at the step cap'] as const

  it('keeps bar height fixed and step text on one ellipsised line across 320..1280 px', async () => {
    await page.viewport(1280, 800)
    await document.fonts.ready
    let current = controlState(true, TEXTS[0])
    const bar = createStepBar({
      target: () => ({ id: 'rxm-0', title: 'rxm · program', controls: current }),
      events: () => ({
        back: () => {},
        forward: () => {},
        toNewest: () => {},
        play: () => {},
        restart: () => {},
        extend: () => {},
      }),
      speed: () => 8,
      setSpeed: () => {},
    })
    const host = document.createElement('div')
    host.className = 'step-bar'
    host.style.position = 'fixed'
    host.style.inset = '0 auto auto 0'
    host.append(bar.el)
    document.body.append(host)

    try {
      let sawEllipsis = false
      for (const withContinue of [false, true]) {
        for (let w = 320; w <= 1280; w += 15) {
          host.style.width = `${w}px`
          const measure = (text: string) => {
            current = { ...controlState(true, text), continueLabel: withContinue ? 'continue' : null }
            bar.update()
            const step = barStepOf(host)
            return {
              barHeight: host.getBoundingClientRect().height,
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
            expect.soft(m.barHeight, `${tag}: bar height`).toBe(base.barHeight)
            expect.soft(m.lines, `${tag}: step lines`).toBe(1)
            expect.soft(m.title, `${tag}: step title`).toBe(text)
            expect.soft(m.textOverflow, `${tag}: text-overflow`).toBe('ellipsis')
            expect.soft(m.clientWidth, `${tag}: step stays readable`).toBeGreaterThanOrEqual(40)
            if (text === TEXTS[2] && m.ellipsised) sawEllipsis = true
          }
        }
      }
      expect(sawEllipsis, 'long step text ellipsises at tight widths').toBe(true)

      host.style.width = '1280px'
      current = { ...controlState(true, TEXTS[0]), continueLabel: 'continue' }
      bar.update()
      const step = barStepOf(host)
      const extend = host.querySelector<HTMLButtonElement>('button.extend') as HTMLButtonElement
      const gap = extend.getBoundingClientRect().left - step.getBoundingClientRect().right
      expect(Math.abs(gap - space('--space-2')), `gap before continue: ${gap}px`).toBeLessThanOrEqual(0.5)
      expect(step.getBoundingClientRect().width, 'short step fits its text, not the whole bar').toBeLessThan(200)
    } finally {
      host.remove()
    }
  })
})
