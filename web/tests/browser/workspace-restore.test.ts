import { beforeAll, describe, expect, it } from 'vitest'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { acceptsLine } from '../../src/view-flags'
import { PRESETS, parseWorkspace, serializeWorkspace } from '../../src/workspace'
import { fourViewWorkspace, SHELL, showFourViews, stateIdle, until } from './harness'

/**
 * **A STORED VERSION 2 WORKSPACE, THROUGH THE REAL APP** — Plan 7 part 2 spec §3. Seeded before `main.ts`
 * is imported, because `main()` runs once per page and reads storage once. The version 1 path is
 * `layout-restore.test.ts`'s, which seeds a version 1 layout and checks it comes back as version 2.
 */

beforeAll(async () => {
  localStorage.setItem(
    LAYOUT_STORAGE_KEY,
    serializeWorkspace({
      ...fourViewWorkspace(),
      speed: 250,
      focused: 'tm-0',
      panels: { 'tm-0': { rules: false }, 'rxm-0': { heap: false } },
    }),
  )
  document.body.innerHTML = SHELL
  await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
})

const rulesToggle = (): HTMLButtonElement | null =>
  document.querySelector<HTMLButtonElement>('[data-leaf="tm-0"] [data-panel="rules"] .panel-toggle')
const rxmToggle = (name: string): HTMLButtonElement | null =>
  document.querySelector<HTMLButtonElement>(`[data-leaf="rxm-0"] [data-panel="${name}"] .panel-toggle`)

describe('a restored workspace', () => {
  it('opens the TM view with its rules panel closed, as stored', () => {
    expect(rulesToggle()?.getAttribute('aria-expanded')).toBe('false')
  })

  /**
   * **THE RXM VIEW READS ITS PANELS BACK TOO**, not only stores them: each of the rxm view's panels is read back by name
   * (`pane-host.ts`'s `PANE_BUILD`), and the ones not stored keep their default.
   */
  it('opens the rxm view with its heap panel closed, as stored, and the panels not stored open', () => {
    expect(rxmToggle('heap')?.getAttribute('aria-expanded')).toBe('false')
    for (const name of ['listing', 'registers', 'stack']) {
      expect(rxmToggle(name)?.getAttribute('aria-expanded'), name).toBe('true')
    }
  })

  /**
   * **ONE SPEED, IN EVERY VIEW THAT STEPS** — spec §8. The stored 250/s has to reach every view's select,
   * which is the restore and the fan-out in one assertion: `main.ts`'s `setSpeed` draws so every step
   * control repaints, and `step-controls.ts` reads the workspace's speed on every update.
   */
  // **SCOPED TO `.view-steps`.** The step bar is a second `stepControls` instance (`step-bar.ts`), so a
  // page-wide `.controls select.speed` finds four — and this case's own name says "every view that steps",
  // which is the λ, rxm and TM views of the four-view tree this file seeds. The bar's copy is asserted on its
  // own line below rather than dropped: one global speed means the bar shows it too (spec §8).
  it('shows the restored speed in every view that steps', () => {
    expect(
      [...document.querySelectorAll<HTMLSelectElement>('.view-steps .controls select.speed')].map((el) => el.value),
    ).toEqual(['250', '250', '250'])
    expect(document.querySelector<HTMLSelectElement>('#step-bar select.speed')?.value).toBe('250')
  })

  it('changes the speed in every view at once', () => {
    const first = document.querySelector<HTMLSelectElement>('[data-leaf="lambda-0"] select.speed')
    if (first === null) throw new Error('no speed control on the λ view')
    first.value = '1000'
    first.dispatchEvent(new Event('change'))
    expect(document.querySelector<HTMLSelectElement>('[data-leaf="rxm-0"] select.speed')?.value).toBe('1000')
    expect(document.querySelector<HTMLSelectElement>('[data-leaf="tm-0"] select.speed')?.value).toBe('1000')
    // THE BAR IS A STEP CONTROL ON THE PAGE TOO, so "every step control reflects a change at once"
    // (spec §8) includes it — even while the `steps` switch has it hidden.
    expect(document.querySelector<HTMLSelectElement>('#step-bar select.speed')?.value).toBe('1000')
    expect(parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY), acceptsLine)?.speed).toBe(1000)
    // BACK TO WHAT WAS RESTORED — every test in this file reads one page, and the next one asserts the
    // stored speed is still the seeded 250.
    first.value = '250'
    first.dispatchEvent(new Event('change'))
  })

  it('keeps what it restored when it writes back', () => {
    const ws = parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY), acceptsLine)
    expect(ws?.speed).toBe(250)
    expect(ws?.switches).toEqual(PRESETS.explorer)
  })

  it('records a panel toggle against the view it happened in', () => {
    rulesToggle()?.click()
    expect(parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY), acceptsLine)?.panels['tm-0']).toEqual({
      rules: true,
    })
    rxmToggle('heap')?.click()
    expect(parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY), acceptsLine)?.panels['rxm-0']).toEqual({
      heap: true,
    })
    // BACK TO WHAT WAS RESTORED, for the case below, which reads the whole stored `panels`.
    rxmToggle('heap')?.click()
    expect(parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY), acceptsLine)?.panels['rxm-0']).toEqual({
      heap: false,
    })
  })

  /**
   * **A LEAF ID COMES BACK, AND ITS OLD PANEL STATE MUST NOT COME WITH IT.** A default arrangement re-mints
   * `source`, `lambda-0`, `rxm-0` and `tm-0` as literals, so *reset preset* after closing the TM view hands the
   * id to a new view. Without `main.ts` normalising the workspace against the live tree, the write would drop
   * the closed view's panel state and MEMORY would keep it — so this same sequence would open the rules panel
   * closed, and open it open after a reload, from the same clicks.
   */
  /**
   * **THE PANEL IS CLOSED FIRST, SO THAT `true` AFTERWARDS MEANS SOMETHING.** `TmPane`'s default is
   * `panels.rules ?? true`, so with the panel open before the close, both readings would be `true` whether the
   * re-minted view inherited the closed one's state or fell back to the default. Toggling rules SHUT before the
   * close makes the stored state `false` and the default `true`, so the assertion after the reset distinguishes
   * the two.
   */
  it('does not give a re-minted view the panel state of the one that closed', async () => {
    expect(rulesToggle()?.getAttribute('aria-expanded')).toBe('true')
    rulesToggle()?.click()
    expect(rulesToggle()?.getAttribute('aria-expanded'), 'the rules panel did not shut').toBe('false')
    expect(parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY), acceptsLine)?.panels).toEqual({
      'tm-0': { rules: false },
      'rxm-0': { heap: false },
    })
    document.querySelector<HTMLButtonElement>('[data-leaf="tm-0"] button.view-close')?.click()
    await until(() => document.querySelector('[data-leaf="tm-0"]') === null, 'the TM view to close')
    document.querySelector<HTMLButtonElement>('#reset-preset')?.click()
    await until(() => document.querySelector('[data-leaf="tm-0"]') !== null, 'the TM view to come back')
    expect(rulesToggle()?.getAttribute('aria-expanded'), 'the re-minted view inherited a closed panel').toBe('true')
    // THE RXM VIEW LEFT WITH THE RESET, WHICH PUTS THE SOURCE BESIDE THE TM VIEW (the view layouts spec §4.6), and its
    // stored heap panel went with it — from storage and from memory alike, which is the agreement this case is about:
    // the view its toggle brings back is a new one, with its heap panel open as a new view's is.
    expect(document.querySelector('[data-leaf="rxm-0"]'), 'the reset kept the rxm view').toBeNull()
    expect(parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY), acceptsLine)?.panels).toEqual({})
    await showFourViews()
    await until(() => document.querySelector('[data-leaf="rxm-0"]') !== null, 'the rxm view to come back')
    expect(rxmToggle('heap')?.getAttribute('aria-expanded'), 'the new rxm view inherited a closed panel').toBe('true')
  })

  it('records which view has focus', () => {
    // THE TM VIEW FIRST, SINCE THE CASE ABOVE LEFT THE FOCUS IN THE λ VIEW (`showFourViews`): from there, the λ view
    // would be on record as focused before this case focused it, and the line below would pass without its gesture.
    document.querySelector<HTMLElement>('[data-leaf="tm-0"] .controls button:not([disabled])')?.focus()
    expect(parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY), acceptsLine)?.focused).toBe('tm-0')
    document.querySelector<HTMLElement>('[data-leaf="lambda-0"] .controls button:not([disabled])')?.focus()
    expect(parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY), acceptsLine)?.focused).toBe('lambda-0')
    document.querySelector<HTMLElement>('[data-leaf="source"] .cm-content')?.focus()
    expect(parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY), acceptsLine)?.focused).toBe('source')
  })
})
