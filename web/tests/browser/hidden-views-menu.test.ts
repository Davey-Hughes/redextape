import { beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { leaves } from '../../src/layout'
import { parseWorkspace } from '../../src/workspace'
import { mountAt, mounted, pressed, selectedTab, storedLayoutText, tabLeaves } from './harness'
import { HIDDEN_NONE, hiddenButton, readHidden } from './hidden-views-fixture'
import { clickToggle, userPickWorkspace, userSplit } from './user-event-fixture'

/**
 * `hidden ▾`, the header's read-only list of what the `views` toggles keep off the screen (`hidden-views.ts`).
 *
 * **THE CASES ARE A SEQUENCE ON ONE PAGE**, from the four views `setup.ts` stores, each from the state the one before
 * left and each asserting it first, so one run alone fails on its precondition and not on a wrong page. Each case's
 * gesture is by the pointer, and its read is from the keyboard, by `readHidden`, which holds that opening and closing
 * the list left the workspace as it was.
 */

/** The kinds of the views on the page, in the header's order: a precondition that names no leaf id. */
const shownKinds = (): string[] => pressed()
/** The word a row names a view's kind by (`layout.ts`'s `KIND_WORD`), for the four kinds these cases show. */
const WORD: Record<string, string> = { source: 'source', lambda: 'λ', tm: 'TM', rxm: 'rxm' }

/** The kind of the view `leaf` in the tree on screen, as stored: a Stage tab names a leaf and not its kind. */
const kindOf = (leaf: string): string =>
  leaves(parseWorkspace(storedLayoutText() ?? '')?.tree ?? { kind: 'leaf', id: '', pane: 'source' }).find(
    (l) => l.id === leaf,
  )?.pane ?? ''
/** The `✕` of the one view of `kind` on the page. */
const closeOf = (kind: string): HTMLElement =>
  document.querySelector(`#views [data-leaf][data-kind="${kind}"]:not([role="tab"]) button.view-close`) as HTMLElement

const ALL = 'source, λ, TM and rxm'

describe('hidden ▾', () => {
  beforeAll(() => mountAt(1280, 896))

  it('is reached from the toggles by Tab, and with four views shown lists nothing in either group', async () => {
    expect(shownKinds(), 'precondition: the four views').toEqual(['source', 'lambda', 'tm', 'rxm'])
    expect(tabLeaves(), 'precondition: tiles, no Stage tab').toEqual([])
    const toggles = [...document.querySelectorAll<HTMLButtonElement>('#views-shown button.view-toggle')]
    ;(toggles[toggles.length - 1] as HTMLButtonElement).focus()
    await userEvent.tab()
    expect(document.activeElement, 'Tab from the last toggle').toBe(hiddenButton())
    expect(await readHidden()).toEqual(HIDDEN_NONE)
  })

  it('lists the view a toggle hid as parked, and the arrangement it left as remembered', async () => {
    await clickToggle('rxm')
    expect(shownKinds(), 'precondition: the rxm view hidden').toEqual(['source', 'lambda', 'tm'])
    expect(await readHidden()).toEqual({ parked: [`rxm view last shown in ${ALL}`], remembered: [ALL] })
  })

  /**
   * **ONE VIEW, ONE ROW.** Hidden from source and TM, the TM view is held by two remembered trees, source, λ and TM and
   * source and TM, as the same leaf.
   */
  it('lists a parked view once where two remembered trees hold it', async () => {
    await clickToggle('lambda')
    expect(shownKinds(), 'precondition: source and TM').toEqual(['source', 'tm'])
    await clickToggle('tm')
    expect(shownKinds(), 'precondition: the source alone').toEqual(['source'])
    expect(await readHidden()).toEqual({
      parked: [
        'λ view last shown in source, λ and TM',
        'TM view last shown in source and TM',
        `rxm view last shown in ${ALL}`,
      ],
      remembered: [ALL, 'source, λ and TM', 'source and TM'],
    })
  })

  /**
   * **A `✕` CLOSES A VIEW, AND A CLOSED VIEW IS NOT PARKED** (the view layouts spec §5.1), though the tree before the
   * `✕` is remembered and names it: shown again by its toggle, the TM view is the parked one, and its `✕` closes it.
   */
  it('lists the tree a ✕ left as remembered, and the view it closed nowhere', async () => {
    await clickToggle('tm')
    expect(shownKinds(), 'precondition: source and TM').toEqual(['source', 'tm'])
    await userEvent.click(closeOf('tm'))
    expect(shownKinds(), 'precondition: the TM view closed').toEqual(['source'])
    const { parked, remembered } = await readHidden()
    expect(parked).toEqual(['λ view last shown in source, λ and TM', `rxm view last shown in ${ALL}`])
    expect(remembered).toEqual([ALL, 'source, λ and TM', 'source and TM'])
  })

  /**
   * **THE SOURCE VIEW'S EDITOR OUTLIVES A `✕`, AND THAT DOES NOT MAKE IT PARKED** (`pane-host.ts`'s `sourceParked`): its
   * own `✕` closes it as any view's does, and its toggle, which switches, parks it.
   */
  it('does not list the source view a ✕ closed, and lists the one a toggle hid', async () => {
    await clickToggle('tm')
    expect(shownKinds(), 'precondition: source and TM').toEqual(['source', 'tm'])
    await userEvent.click(closeOf('source'))
    expect(shownKinds(), 'precondition: the source view closed').toEqual(['tm'])
    expect((await readHidden()).parked.some((r) => r.startsWith('source view'))).toBe(false)
    await clickToggle('source')
    expect(shownKinds(), 'precondition: the source view back').toEqual(['source', 'tm'])
    await clickToggle('source')
    expect(shownKinds(), 'precondition: the source view hidden by its toggle').toEqual(['tm'])
    expect((await readHidden()).parked).toContain('source view last shown in source and TM')
  })

  it('tells two parked views of one kind apart', async () => {
    await clickToggle('source')
    await clickToggle('lambda')
    expect(shownKinds(), 'precondition: source, λ and TM').toEqual(['source', 'lambda', 'tm'])
    const lambda = mounted().find((leaf) => kindOf(leaf) === 'lambda') as string
    expect(await userSplit(lambda, 'same'), 'precondition: a second λ view').not.toBeNull()
    await clickToggle('lambda')
    expect(shownKinds(), 'precondition: both λ views hidden').toEqual(['source', 'tm'])
    const { parked } = await readHidden()
    expect(parked.filter((r) => r.startsWith('λ view'))).toEqual([
      'λ view 1 of 2 last shown in source, λ ×2 and TM',
      'λ view 2 of 2 last shown in source, λ ×2 and TM',
    ])
  })

  /** **A STAGE TAB THAT IS NOT SELECTED IS IN THE ARRANGEMENT ON SCREEN**, and has a tab that names it: not parked. */
  it('does not list a Stage tab that is not selected as parked', async () => {
    await userPickWorkspace('[data-preset="stage"]')
    const unselected = tabLeaves().filter((leaf) => leaf !== selectedTab())
    expect(unselected.length, 'precondition: a Stage tab that is not selected').toBeGreaterThan(0)
    const { parked } = await readHidden()
    for (const leaf of unselected) {
      const word = WORD[kindOf(leaf)] ?? `the kind of ${leaf}`
      expect(
        parked.some((r) => r.startsWith(`${word} view`)),
        `the ${word} tab listed as parked`,
      ).toBe(false)
    }
  })
})
