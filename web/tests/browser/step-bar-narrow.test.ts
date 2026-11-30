import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { buttonOf, isShown, menuOfId, presetOf, SHELL, stateIdle, stepBar, until } from './harness'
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
