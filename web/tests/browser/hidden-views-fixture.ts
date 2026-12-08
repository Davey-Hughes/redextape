import { expect } from 'vitest'
import { userEvent } from 'vitest/browser'
import { HIDDEN_EMPTY } from '../../src/hidden-views'
import { mounted, storedLayoutText, until } from './harness'

/** The header's `hidden ▾` button, which opens the list of what the `views` toggles keep off the screen. */
export const hiddenButton = (): HTMLButtonElement =>
  document.querySelector<HTMLButtonElement>('#hidden-views') as HTMLButtonElement

/** The popover `hidden ▾` opens. */
export const hiddenMenu = (): HTMLElement => document.querySelector<HTMLElement>('#hidden-views-menu') as HTMLElement

/** The rows of one group, each its name and where it was last shown, as the page draws them. */
const rows = (group: 'parked' | 'remembered'): string[] =>
  [...hiddenMenu().querySelectorAll<HTMLElement>(`ul[data-group="${group}"] > li`)].map((li) => li.textContent ?? '')

/** Both groups as `hidden ▾` lists them where nothing is kept off the screen. */
export const HIDDEN_NONE = { parked: [HIDDEN_EMPTY.parked], remembered: [HIDDEN_EMPTY.remembered] }

/**
 * Open `hidden ▾` from the keyboard, with the focus put on it, read both groups, and close it with Escape.
 *
 * Opening, reading and closing leave the views and the stored workspace as they were. Focus stays on `hidden ▾`
 * while the list is open and after Escape closes it.
 */
export async function readHidden(): Promise<{ parked: string[]; remembered: string[] }> {
  const before = { views: mounted(), stored: storedLayoutText() }
  hiddenButton().focus()
  await userEvent.keyboard('{Enter}')
  await until(() => hiddenMenu().matches(':popover-open'), 'hidden ▾ to open')
  expect(hiddenButton().getAttribute('aria-expanded')).toBe('true')
  expect(document.activeElement, 'opening moved the focus').toBe(hiddenButton())
  const read = { parked: rows('parked'), remembered: rows('remembered') }
  await userEvent.keyboard('{Escape}')
  await until(() => !hiddenMenu().matches(':popover-open'), 'Escape to close hidden ▾')
  expect(hiddenButton().getAttribute('aria-expanded')).toBe('false')
  expect(document.activeElement, 'Escape did not leave the focus on hidden ▾').toBe(hiddenButton())
  expect(mounted(), 'the views on the page').toEqual(before.views)
  expect(storedLayoutText(), 'the stored workspace').toBe(before.stored)
  return read
}
